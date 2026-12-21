//! Mesin pilot: menjalankan rencana yang sudah disetujui, langkah demi langkah.
//!
//! Putaran satu langkah: screenshot → AI membalas aksi → pengaman → tangan →
//! screenshot baru, sampai AI menyatakan selesai, minta bantuan, atau batas tercapai.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::providers::pilot::{
    Call, CallKind, CallResult, HelpKind, Outcome, PilotProvider, StepContext, StepSession, Turn,
};

use super::action::{Action, Point};
use super::geometry::Scale;
use super::hands::{HandError, Hands};
use super::plan::Plan;
use super::report::{merge_spans, BlurSpan, RunOutcome, RunReport, Span, StepReport, StepStatus};
use super::safety::{Budget, BudgetExceeded, StopFlag};
use super::screen::{Capture, Screen};

/// Batas giliran AI dalam satu langkah, supaya pilot tidak berputar tanpa akhir.
pub const MAX_TURNS_PER_STEP: usize = 30;
/// Ruang di sekeliling kotak isian rahasia saat diburamkan.
const BLUR_MARGIN_PX: i32 = 16;

const SECRET_FILLED: &str =
    "The human filled in the private field themselves. Do not inspect, clear or retype it. Continue the step.";
const RISK_APPROVED: &str = "The human approved. Proceed with this step only.";

/// Perekam layar. Diisi oleh bagian perekam; sampai itu ada dipakai `NoRecorder`.
pub trait Recorder: Send {
    fn start(&mut self) -> AppResult<()>;
    /// Menandai awal satu langkah di rekaman.
    fn mark(&mut self, label: &str);
    fn stop(&mut self);
}

pub struct NoRecorder;

impl Recorder for NoRecorder {
    fn start(&mut self) -> AppResult<()> {
        Ok(())
    }
    fn mark(&mut self, _label: &str) {}
    fn stop(&mut self) {}
}

/// Keputusan pengguna saat pilot menunggu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    /// Lanjut: isian rahasia sudah diisi, atau aksi berisiko diizinkan.
    Continue,
    /// Ulangi langkah yang gagal.
    Retry,
    /// Lewati langkah ini.
    Skip,
    Stop,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RunState {
    Countdown {
        seconds: u32,
    },
    /// AI sedang memutuskan aksi berikutnya.
    Thinking,
    /// Tangan sedang menjalankan aksi.
    Acting,
    /// Menunggu pengguna mengisi data rahasia. Layar tidak dikirim ke AI.
    WaitingSecret,
    /// Menunggu izin untuk aksi berisiko.
    WaitingRisky {
        reason: String,
    },
    /// Langkah gagal setelah dicoba ulang. `error` diisi bila sebabnya galat layanan.
    WaitingFailed {
        reason: String,
        error: Option<AppError>,
    },
    Finished,
    Stopped,
    Failed {
        error: AppError,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: RunState,
    /// Nomor langkah yang sedang dikerjakan, mulai dari 1. 0 = belum mulai.
    pub step_number: usize,
    pub step_total: usize,
    pub step_title: String,
    pub actions: u32,
    pub tokens_used: u64,
    pub token_limit: u64,
    pub cost_usd: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub countdown_seconds: u32,
    pub countdown_tick: Duration,
    /// Jeda setelah aksi supaya layar sempat berubah sebelum difoto.
    pub settle: Duration,
    pub poll: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            countdown_seconds: 3,
            countdown_tick: Duration::from_secs(1),
            settle: Duration::from_millis(600),
            poll: Duration::from_millis(50),
        }
    }
}

pub struct Engine<'a> {
    pub provider: &'a dyn PilotProvider,
    pub screen: &'a mut dyn Screen,
    pub hands: &'a mut Hands,
    pub recorder: &'a mut dyn Recorder,
    pub budget: Budget,
    pub stop: StopFlag,
    pub decisions: UnboundedReceiver<Decision>,
    pub emit: &'a (dyn Fn(Status) + Send + Sync),
    /// Jam: milidetik sejak sesi dibuat.
    pub clock: Box<dyn Fn() -> u64 + Send + Sync>,
    pub timing: Timing,
}

enum StepEnd {
    Done,
    Skipped,
    Stopped,
    /// Langkah tidak selesai. `error` = galat layanan atau perangkat, bila ada.
    Failed {
        reason: String,
        error: Option<AppError>,
    },
    /// Batas token atau biaya habis: sesi berakhir.
    Budget(BudgetExceeded),
}

enum Wait {
    Decision(Decision),
    Stopped,
}

struct Progress {
    step_number: usize,
    step_total: usize,
    step_title: String,
    actions: u32,
    origin_ms: u64,
    cuts: Vec<Span>,
    blurs: Vec<BlurSpan>,
    steps: Vec<StepReport>,
    scale: Option<Scale>,
}

/// Menjalankan pekerjaan yang menahan thread (mouse, screenshot) tanpa
/// menghambat tugas lain di runtime.
fn blocking<T>(work: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current().map(|handle| handle.runtime_flavor()) {
        Ok(tokio::runtime::RuntimeFlavor::MultiThread) => tokio::task::block_in_place(work),
        _ => work(),
    }
}

fn budget_error(kind: BudgetExceeded) -> AppError {
    AppError::with_detail(
        ErrorCode::PilotBudget,
        match kind {
            BudgetExceeded::Tokens => "tokens",
            BudgetExceeded::Cost => "cost",
        },
    )
}

impl Engine<'_> {
    pub async fn run(mut self, plan: &Plan) -> RunReport {
        let mut progress = Progress {
            step_number: 0,
            step_total: plan.steps.len(),
            step_title: String::new(),
            actions: 0,
            origin_ms: 0,
            cuts: Vec::new(),
            blurs: Vec::new(),
            steps: Vec::new(),
            scale: None,
        };

        for seconds in (1..=self.timing.countdown_seconds).rev() {
            self.emit_state(&progress, RunState::Countdown { seconds });
            if self.sleep(self.timing.countdown_tick).await.is_err() {
                return self.finish(progress, RunState::Stopped);
            }
        }
        if let Err(error) = self.recorder.start() {
            return self.finish(progress, RunState::Failed { error });
        }
        progress.origin_ms = (self.clock)();

        let titles: Vec<String> = plan.steps.iter().map(|step| step.title.clone()).collect();
        let mut end_state = RunState::Finished;
        for (index, step) in plan.steps.iter().enumerate() {
            progress.step_number = index + 1;
            progress.step_title = step.title.clone();
            self.recorder.mark(&format!("langkah-{}", index + 1));
            let start_ms = self.now(&progress);
            let context = StepContext {
                number: index + 1,
                titles: titles.clone(),
                step: step.clone(),
            };

            let end = self.run_step_with_retry(&mut progress, &context).await;
            blocking(|| self.hands.release_all());
            let status = match &end {
                StepEnd::Done => StepStatus::Done,
                StepEnd::Skipped => StepStatus::Skipped,
                StepEnd::Failed { .. } | StepEnd::Budget(_) => StepStatus::Failed,
                StepEnd::Stopped => StepStatus::Stopped,
            };
            progress.steps.push(StepReport {
                number: index + 1,
                title: step.title.clone(),
                start_ms,
                end_ms: self.now(&progress),
                status,
            });
            match end {
                StepEnd::Done | StepEnd::Skipped => {}
                StepEnd::Stopped => {
                    end_state = RunState::Stopped;
                    break;
                }
                StepEnd::Budget(kind) => {
                    end_state = RunState::Failed {
                        error: budget_error(kind),
                    };
                    break;
                }
                // `run_step_with_retry` hanya mengembalikan gagal bila pengguna memilih berhenti.
                StepEnd::Failed { .. } => {
                    end_state = RunState::Stopped;
                    break;
                }
            }
        }
        self.finish(progress, end_state)
    }

    fn finish(&mut self, progress: Progress, state: RunState) -> RunReport {
        blocking(|| self.hands.release_all());
        self.recorder.stop();
        self.emit_state(&progress, state.clone());
        RunReport {
            outcome: match state {
                RunState::Finished => RunOutcome::Finished,
                RunState::Failed { .. } => RunOutcome::Failed,
                _ => RunOutcome::Stopped,
            },
            steps: progress.steps,
            cuts: merge_spans(progress.cuts),
            blurs: progress.blurs,
            usage: self.budget.used(),
            cost_usd: self.budget.cost_usd(),
        }
    }

    fn now(&self, progress: &Progress) -> u64 {
        (self.clock)().saturating_sub(progress.origin_ms)
    }

    fn emit_state(&self, progress: &Progress, state: RunState) {
        (self.emit)(Status {
            state,
            step_number: progress.step_number,
            step_total: progress.step_total,
            step_title: progress.step_title.clone(),
            actions: progress.actions,
            tokens_used: self.budget.used().total(),
            token_limit: self.budget.token_limit(),
            cost_usd: self.budget.cost_usd(),
        });
    }

    /// Tidur yang bisa dipotong henti darurat.
    fn sleep(
        &self,
        duration: Duration,
    ) -> impl std::future::Future<Output = Result<(), ()>> + Send + 'static {
        // Tidak meminjam `self` selama menunggu, supaya mesin bisa pindah thread.
        let stop = self.stop.clone();
        let poll = self.timing.poll;
        async move {
            let mut left = duration;
            while !left.is_zero() {
                if stop.is_stopped() {
                    return Err(());
                }
                let slice = left.min(poll);
                tokio::time::sleep(slice).await;
                left -= slice;
            }
            if stop.is_stopped() {
                Err(())
            } else {
                Ok(())
            }
        }
    }

    /// Menunggu keputusan pengguna. Waktu tunggu dicatat: diburamkan untuk
    /// data rahasia, dipotong untuk yang lain.
    async fn wait(
        &mut self,
        progress: &mut Progress,
        state: RunState,
        blur: Option<Option<[i32; 4]>>,
    ) -> Wait {
        blocking(|| self.hands.release_all());
        // Keputusan lama (mis. F9 tertekan sebelum jeda) tidak berlaku untuk jeda ini.
        while self.decisions.try_recv().is_ok() {}
        self.emit_state(progress, state);
        let start_ms = self.now(progress);
        let result = loop {
            if self.stop.is_stopped() {
                break Wait::Stopped;
            }
            tokio::select! {
                decision = self.decisions.recv() => match decision {
                    Some(Decision::Stop) | None => {
                        self.stop.stop();
                        break Wait::Stopped;
                    }
                    Some(decision) => break Wait::Decision(decision),
                },
                _ = tokio::time::sleep(self.timing.poll) => {}
            }
        };
        let end_ms = self.now(progress);
        match blur {
            Some(area) => progress.blurs.push(BlurSpan {
                start_ms,
                end_ms,
                area,
            }),
            None => progress.cuts.push(Span { start_ms, end_ms }),
        }
        result
    }

    async fn run_step_with_retry(
        &mut self,
        progress: &mut Progress,
        context: &StepContext,
    ) -> StepEnd {
        if context.step.secret {
            // Langkah rahasia tidak pernah dikirim ke AI: tanpa screenshot, tanpa aksi.
            return match self
                .wait(progress, RunState::WaitingSecret, Some(None))
                .await
            {
                Wait::Decision(Decision::Skip) => StepEnd::Skipped,
                Wait::Decision(_) => StepEnd::Done,
                Wait::Stopped => StepEnd::Stopped,
            };
        }
        let mut attempt = 0;
        loop {
            attempt += 1;
            let (reason, error) = match self.run_step(progress, context).await {
                StepEnd::Failed { reason, error } => (reason, error),
                other => return other,
            };
            // Kegagalan pertama tanpa galat layanan dicoba ulang sekali secara otomatis.
            if attempt == 1 && error.is_none() {
                continue;
            }
            let state = RunState::WaitingFailed {
                reason: reason.clone(),
                error: error.clone(),
            };
            match self.wait(progress, state, None).await {
                Wait::Decision(Decision::Skip) => return StepEnd::Skipped,
                Wait::Decision(_) => continue,
                Wait::Stopped => return StepEnd::Stopped,
            }
        }
    }

    fn capture(&mut self, progress: &mut Progress) -> AppResult<Capture> {
        let capture = blocking(|| self.screen.capture())?;
        progress.scale = Some(capture.scale);
        Ok(capture)
    }

    /// Satu giliran AI. Waktunya dicatat sebagai jeda berpikir.
    async fn think(
        &mut self,
        progress: &mut Progress,
        session: &mut dyn StepSession,
        results: &[CallResult],
        capture: &Capture,
    ) -> Result<Turn, StepEnd> {
        self.emit_state(progress, RunState::Thinking);
        let start_ms = self.now(progress);
        let stop = self.stop.clone();
        let poll = self.timing.poll;
        let outcome = tokio::select! {
            turn = session.turn(results, None, Some(capture)) => Some(turn),
            _ = async { while !stop.is_stopped() { tokio::time::sleep(poll).await } } => None,
        };
        progress.cuts.push(Span {
            start_ms,
            end_ms: self.now(progress),
        });
        let turn = match outcome {
            None => return Err(StepEnd::Stopped),
            Some(Err(error)) => {
                return Err(StepEnd::Failed {
                    reason: String::new(),
                    error: Some(error),
                })
            }
            Some(Ok(turn)) => turn,
        };
        if let Err(kind) = self.budget.add(turn.usage) {
            return Err(StepEnd::Budget(kind));
        }
        Ok(turn)
    }

    async fn run_step(&mut self, progress: &mut Progress, context: &StepContext) -> StepEnd {
        if self.stop.is_stopped() {
            return StepEnd::Stopped;
        }
        if let Err(kind) = self.budget.check() {
            return StepEnd::Budget(kind);
        }
        let device_failed = |error: AppError| StepEnd::Failed {
            reason: String::new(),
            error: Some(error),
        };

        let mut session = self.provider.start_step(context);
        let mut capture = match self.capture(progress) {
            Ok(capture) => capture,
            Err(error) => return device_failed(error),
        };
        let mut results: Vec<CallResult> = Vec::new();

        for _ in 0..MAX_TURNS_PER_STEP {
            let turn = match self
                .think(progress, session.as_mut(), &results, &capture)
                .await
            {
                Ok(turn) => turn,
                Err(end) => return end,
            };
            // Balasan tanpa permintaan berarti AI menganggap langkah selesai.
            if turn.calls.is_empty() {
                return StepEnd::Done;
            }
            results = Vec::with_capacity(turn.calls.len());
            let mut failed = false;
            for call in &turn.calls {
                if failed {
                    results.push(CallResult::skipped(&call.id));
                    continue;
                }
                match self.handle_call(progress, call).await {
                    Ok(Handled::Result(result)) => {
                        failed = result.outcome != Outcome::Ok;
                        results.push(result);
                    }
                    Ok(Handled::StepDone) => return StepEnd::Done,
                    Err(end) => return end,
                }
            }
            if self.sleep(self.timing.settle).await.is_err() {
                return StepEnd::Stopped;
            }
            capture = match self.capture(progress) {
                Ok(capture) => capture,
                Err(error) => return device_failed(error),
            };
        }
        StepEnd::Failed {
            reason: "too_many_turns".into(),
            error: None,
        }
    }

    async fn handle_call(
        &mut self,
        progress: &mut Progress,
        call: &Call,
    ) -> Result<Handled, StepEnd> {
        match &call.kind {
            CallKind::Done { .. } => Ok(Handled::StepDone),
            CallKind::Unsupported(message) => Ok(Handled::Result(CallResult::error(
                &call.id,
                message.clone(),
            ))),
            CallKind::Actions(actions) => {
                self.emit_state(progress, RunState::Acting);
                let Some(scale) = progress.scale else {
                    return Ok(Handled::Result(CallResult::error(
                        &call.id,
                        "no screenshot yet",
                    )));
                };
                let mut text = None;
                for action in actions {
                    match blocking(|| self.hands.perform(action, &scale)) {
                        Ok(output) => {
                            if !matches!(action, Action::Screenshot | Action::CursorPosition) {
                                progress.actions += 1;
                            }
                            text = output.or(text);
                        }
                        Err(HandError::Stopped) => return Err(StepEnd::Stopped),
                        Err(HandError::Failed(message)) => {
                            return Ok(Handled::Result(CallResult::error(&call.id, message)));
                        }
                    }
                }
                self.emit_state(progress, RunState::Acting);
                Ok(Handled::Result(CallResult {
                    text,
                    ..CallResult::ok(&call.id)
                }))
            }
            CallKind::Help {
                kind: HelpKind::Stuck,
                reason,
                ..
            } => Err(StepEnd::Failed {
                reason: reason.clone(),
                error: None,
            }),
            CallKind::Help {
                kind: HelpKind::Secret,
                area,
                ..
            } => {
                let area = area
                    .zip(progress.scale)
                    .map(|(area, scale)| blur_area(area, &scale));
                match self
                    .wait(progress, RunState::WaitingSecret, Some(area))
                    .await
                {
                    Wait::Decision(Decision::Skip) => Err(StepEnd::Skipped),
                    Wait::Decision(_) => Ok(Handled::Result(CallResult::with_text(
                        &call.id,
                        SECRET_FILLED,
                    ))),
                    Wait::Stopped => Err(StepEnd::Stopped),
                }
            }
            CallKind::Help {
                kind: HelpKind::Risky,
                reason,
                ..
            } => {
                let state = RunState::WaitingRisky {
                    reason: reason.clone(),
                };
                match self.wait(progress, state, None).await {
                    Wait::Decision(Decision::Continue) => Ok(Handled::Result(
                        CallResult::with_text(&call.id, RISK_APPROVED),
                    )),
                    Wait::Decision(_) => Err(StepEnd::Skipped),
                    Wait::Stopped => Err(StepEnd::Stopped),
                }
            }
        }
    }
}

enum Handled {
    Result(CallResult),
    StepDone,
}

/// Kotak isian dari AI (ukuran screenshot) ke piksel layar, diberi ruang di sekelilingnya.
fn blur_area(area: [i32; 4], scale: &Scale) -> [i32; 4] {
    let a = scale.to_screen(Point::new(area[0].min(area[2]), area[1].min(area[3])));
    let b = scale.to_screen(Point::new(area[0].max(area[2]), area[1].max(area[3])));
    [
        (a.x - BLUR_MARGIN_PX).max(0),
        (a.y - BLUR_MARGIN_PX).max(0),
        (b.x + BLUR_MARGIN_PX).min(scale.screen_width as i32),
        (b.y + BLUR_MARGIN_PX).min(scale.screen_height as i32),
    ]
}

/// Yang wajib ada sebelum pilot boleh jalan. Tidak ada nilai bawaan diam-diam.
pub fn check_ready(
    settings: &crate::settings::PilotSettings,
    plan: &Plan,
) -> AppResult<(Plan, Budget)> {
    if settings.provider.is_none() {
        return Err(AppError::missing_field("pilotProvider"));
    }
    let max_steps = settings
        .max_steps
        .ok_or_else(|| AppError::missing_field("maxSteps"))?;
    let budget =
        Budget::from_settings(settings).ok_or_else(|| AppError::missing_field("tokenLimit"))?;
    Ok((plan.clone().normalized(max_steps)?, budget))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

    use super::*;
    use crate::pilot::action::Key;
    use crate::pilot::hands::testing::{hands, Event, FakeInput};
    use crate::pilot::plan::{PlanInput, PlanStep};
    use crate::pilot::safety::Usage;
    use crate::settings::{Language, PilotProviderId, PilotSettings};

    type Script = Arc<Mutex<VecDeque<AppResult<Turn>>>>;

    #[derive(Default)]
    struct Seen {
        /// (nomor langkah, hasil yang dikirim, ada screenshot)
        turns: Vec<(usize, Vec<CallResult>, bool)>,
        sessions: Vec<usize>,
    }

    struct FakeProvider {
        script: Script,
        seen: Arc<Mutex<Seen>>,
        /// Dipanggil tiap giliran, mis. untuk menyalakan tanda henti.
        on_turn: Option<Arc<dyn Fn(usize) + Send + Sync>>,
    }

    struct FakeSession {
        number: usize,
        script: Script,
        seen: Arc<Mutex<Seen>>,
        on_turn: Option<Arc<dyn Fn(usize) + Send + Sync>>,
    }

    #[async_trait]
    impl PilotProvider for FakeProvider {
        async fn make_plan(&self, _: &PlanInput, _: Language) -> AppResult<(Plan, Usage)> {
            unreachable!()
        }
        fn start_step(&self, context: &StepContext) -> Box<dyn StepSession> {
            self.seen.lock().unwrap().sessions.push(context.number);
            Box::new(FakeSession {
                number: context.number,
                script: self.script.clone(),
                seen: self.seen.clone(),
                on_turn: self.on_turn.clone(),
            })
        }
    }

    #[async_trait]
    impl StepSession for FakeSession {
        async fn turn(
            &mut self,
            results: &[CallResult],
            _: Option<&str>,
            screen: Option<&Capture>,
        ) -> AppResult<Turn> {
            let count = {
                let mut seen = self.seen.lock().unwrap();
                seen.turns
                    .push((self.number, results.to_vec(), screen.is_some()));
                seen.turns.len()
            };
            if let Some(hook) = &self.on_turn {
                hook(count);
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
            self.script
                .lock()
                .unwrap()
                .pop_front()
                .expect("skrip tes habis")
        }
    }

    struct FakeScreen(Arc<AtomicU64>);

    impl Screen for FakeScreen {
        fn capture(&mut self) -> AppResult<Capture> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Capture {
                png_base64: "QUJD".into(),
                scale: Scale::fit(2560, 1440, 1280),
            })
        }
    }

    struct Fixture {
        script: Script,
        seen: Arc<Mutex<Seen>>,
        input: FakeInput,
        stop: StopFlag,
        captures: Arc<AtomicU64>,
        statuses: Arc<Mutex<Vec<Status>>>,
        decisions: UnboundedSender<Decision>,
        receiver: Option<UnboundedReceiver<Decision>>,
        budget: Budget,
        on_turn: Option<Arc<dyn Fn(usize) + Send + Sync>>,
    }

    fn turn(calls: Vec<(&str, CallKind)>) -> AppResult<Turn> {
        Ok(Turn {
            calls: calls
                .into_iter()
                .map(|(id, kind)| Call {
                    id: id.into(),
                    kind,
                })
                .collect(),
            usage: Usage {
                input_tokens: 1_000,
                output_tokens: 100,
            },
        })
    }

    fn done() -> AppResult<Turn> {
        turn(vec![(
            "selesai",
            CallKind::Done {
                summary: String::new(),
            },
        )])
    }

    fn typing(text: &str) -> CallKind {
        CallKind::Actions(vec![Action::Type(text.into())])
    }

    fn plan(titles: &[&str]) -> Plan {
        Plan {
            steps: titles
                .iter()
                .map(|title| PlanStep {
                    title: (*title).into(),
                    instruction: "do it".into(),
                    secret: title.starts_with("rahasia"),
                    ..PlanStep::default()
                })
                .collect(),
        }
    }

    impl Fixture {
        fn new(script: Vec<AppResult<Turn>>) -> Self {
            let (decisions, receiver) = unbounded_channel();
            Self {
                script: Arc::new(Mutex::new(script.into())),
                seen: Arc::default(),
                input: FakeInput::default(),
                stop: StopFlag::new(),
                captures: Arc::default(),
                statuses: Arc::default(),
                decisions,
                receiver: Some(receiver),
                budget: Budget::new(1_000_000, None, None),
                on_turn: None,
            }
        }

        async fn run(&mut self, plan: &Plan) -> RunReport {
            let provider = FakeProvider {
                script: self.script.clone(),
                seen: self.seen.clone(),
                on_turn: self.on_turn.clone(),
            };
            let mut screen = FakeScreen(self.captures.clone());
            let mut hands = hands(&self.input, &self.stop);
            let mut recorder = NoRecorder;
            let statuses = self.statuses.clone();
            let emit = move |status: Status| statuses.lock().unwrap().push(status);
            let started = std::time::Instant::now();
            let engine = Engine {
                provider: &provider,
                screen: &mut screen,
                hands: &mut hands,
                recorder: &mut recorder,
                budget: self.budget.clone(),
                stop: self.stop.clone(),
                decisions: self.receiver.take().unwrap(),
                emit: &emit,
                clock: Box::new(move || started.elapsed().as_millis() as u64),
                timing: Timing {
                    countdown_seconds: 2,
                    countdown_tick: Duration::from_millis(1),
                    settle: Duration::from_millis(1),
                    poll: Duration::from_millis(1),
                },
            };
            engine.run(plan).await
        }

        fn states(&self) -> Vec<RunState> {
            self.statuses
                .lock()
                .unwrap()
                .iter()
                .map(|status| status.state.clone())
                .collect()
        }

        /// Mengirim keputusan begitu pilot masuk keadaan menunggu yang cocok.
        fn decide_when(&self, matches: fn(&RunState) -> bool, decision: Decision) {
            let statuses = self.statuses.clone();
            let sender = self.decisions.clone();
            tokio::spawn(async move {
                loop {
                    if statuses
                        .lock()
                        .unwrap()
                        .last()
                        .is_some_and(|status| matches(&status.state))
                    {
                        let _ = sender.send(decision);
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            });
        }
    }

    #[tokio::test]
    async fn runs_every_step_in_order_with_a_fresh_session_each() {
        let mut fixture = Fixture::new(vec![
            turn(vec![("a1", typing("Halo"))]),
            done(),
            turn(vec![(
                "b1",
                CallKind::Actions(vec![Action::Keys {
                    combo: vec![Key::ENTER],
                    repeat: 1,
                }]),
            )]),
            // Balasan tanpa permintaan juga berarti selesai.
            turn(vec![]),
        ]);
        let report = fixture.run(&plan(&["Ketik", "Enter"])).await;

        assert_eq!(report.outcome, RunOutcome::Finished);
        assert_eq!(
            report
                .steps
                .iter()
                .map(|step| step.status)
                .collect::<Vec<_>>(),
            vec![StepStatus::Done; 2]
        );
        assert_eq!(report.usage.total(), 4_400);
        assert!(
            !report.cuts.is_empty(),
            "jeda berpikir harus tercatat untuk dipotong"
        );
        assert!(report.blurs.is_empty());

        let seen = fixture.seen.lock().unwrap();
        assert_eq!(seen.sessions, vec![1, 2]);
        assert_eq!(seen.turns.len(), 4);
        assert!(seen.turns.iter().all(|(_, _, screenshot)| *screenshot));
        assert!(seen.turns[0].1.is_empty());
        assert_eq!(seen.turns[1].1, vec![CallResult::ok("a1")]);
        assert_eq!(
            fixture
                .input
                .events()
                .iter()
                .filter(|event| matches!(event, Event::Char(_)))
                .count(),
            4
        );

        let states = fixture.states();
        assert_eq!(states[0], RunState::Countdown { seconds: 2 });
        assert_eq!(states[1], RunState::Countdown { seconds: 1 });
        assert_eq!(states.last(), Some(&RunState::Finished));
        let last = fixture.statuses.lock().unwrap().last().cloned().unwrap();
        assert_eq!((last.step_number, last.step_total, last.actions), (2, 2, 2));
    }

    #[tokio::test]
    async fn secret_step_never_reaches_the_ai_and_is_blurred() {
        let mut fixture = Fixture::new(vec![done()]);
        fixture.decide_when(
            |state| *state == RunState::WaitingSecret,
            Decision::Continue,
        );
        let report = fixture
            .run(&plan(&["rahasia: isi kata sandi", "Lanjut"]))
            .await;

        assert_eq!(report.outcome, RunOutcome::Finished);
        // Hanya langkah kedua yang membuka sesi AI dan mengambil screenshot.
        assert_eq!(fixture.seen.lock().unwrap().sessions, vec![2]);
        assert_eq!(fixture.captures.load(Ordering::SeqCst), 1);
        assert_eq!(report.blurs.len(), 1);
        assert_eq!(report.blurs[0].area, None);
    }

    #[tokio::test]
    async fn secret_field_found_by_the_ai_pauses_without_screenshots() {
        let help = CallKind::Help {
            kind: HelpKind::Secret,
            reason: "Kata sandi".into(),
            area: Some([100, 200, 300, 240]),
        };
        let mut fixture = Fixture::new(vec![
            turn(vec![("h1", help), ("t1", typing("lanjut"))]),
            done(),
        ]);
        let captures = fixture.captures.clone();
        let statuses = fixture.statuses.clone();
        let sender = fixture.decisions.clone();
        tokio::spawn(async move {
            loop {
                if statuses
                    .lock()
                    .unwrap()
                    .last()
                    .is_some_and(|status| status.state == RunState::WaitingSecret)
                {
                    // Selama menunggu, tidak ada screenshot baru.
                    let before = captures.load(Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(15)).await;
                    assert_eq!(captures.load(Ordering::SeqCst), before);
                    let _ = sender.send(Decision::Continue);
                    return;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        });
        let report = fixture.run(&plan(&["Masuk"])).await;

        assert_eq!(report.outcome, RunOutcome::Finished);
        // Kotak 100..300 × 200..240 di screenshot 1280 → layar 2560, plus ruang 16 px.
        assert_eq!(report.blurs[0].area, Some([185, 385, 617, 497]));
        assert!(report.blurs[0].end_ms >= report.blurs[0].start_ms + 15);
        let seen = fixture.seen.lock().unwrap();
        assert_eq!(
            seen.turns[1].1[0],
            CallResult::with_text("h1", SECRET_FILLED)
        );
        assert_eq!(seen.turns[1].1[1].outcome, Outcome::Ok);
    }

    #[tokio::test]
    async fn stuck_step_is_retried_once_then_asks_the_user() {
        let stuck = || {
            turn(vec![(
                "s",
                CallKind::Help {
                    kind: HelpKind::Stuck,
                    reason: "Tombol tidak ada".into(),
                    area: None,
                },
            )])
        };
        let mut fixture = Fixture::new(vec![stuck(), stuck(), done()]);
        fixture.decide_when(
            |state| matches!(state, RunState::WaitingFailed { .. }),
            Decision::Skip,
        );
        let report = fixture.run(&plan(&["Sulit", "Mudah"])).await;

        assert_eq!(report.outcome, RunOutcome::Finished);
        assert_eq!(report.steps[0].status, StepStatus::Skipped);
        assert_eq!(report.steps[1].status, StepStatus::Done);
        assert_eq!(fixture.seen.lock().unwrap().sessions, vec![1, 1, 2]);
        let asked = fixture
            .states()
            .into_iter()
            .filter(|state| matches!(state, RunState::WaitingFailed { .. }))
            .count();
        assert_eq!(asked, 1);
    }

    #[tokio::test]
    async fn service_errors_ask_the_user_without_a_silent_retry() {
        let mut fixture = Fixture::new(vec![Err(AppError::new(ErrorCode::Network)), done()]);
        fixture.decide_when(
            |state| matches!(state, RunState::WaitingFailed { .. }),
            Decision::Retry,
        );
        let report = fixture.run(&plan(&["Satu"])).await;

        assert_eq!(report.outcome, RunOutcome::Finished);
        assert_eq!(fixture.seen.lock().unwrap().sessions, vec![1, 1]);
        assert!(fixture.states().contains(&RunState::WaitingFailed {
            reason: String::new(),
            error: Some(AppError::new(ErrorCode::Network)),
        }));
    }

    #[tokio::test]
    async fn failed_action_is_reported_and_later_actions_are_skipped() {
        let mut fixture = Fixture::new(vec![
            turn(vec![
                ("bad", CallKind::Unsupported("unknown key: nope".into())),
                ("next", typing("x")),
            ]),
            done(),
        ]);
        let report = fixture.run(&plan(&["Satu"])).await;
        assert_eq!(report.outcome, RunOutcome::Finished);
        let seen = fixture.seen.lock().unwrap();
        assert_eq!(
            seen.turns[1].1,
            vec![
                CallResult::error("bad", "unknown key: nope"),
                CallResult::skipped("next")
            ]
        );
        assert!(fixture.input.events().is_empty());
    }

    #[tokio::test]
    async fn risky_action_needs_permission() {
        let risky = || {
            turn(vec![
                (
                    "r",
                    CallKind::Help {
                        kind: HelpKind::Risky,
                        reason: "Bayar".into(),
                        area: None,
                    },
                ),
                ("t", typing("ok")),
            ])
        };
        let mut fixture = Fixture::new(vec![risky(), done()]);
        fixture.decide_when(
            |state| matches!(state, RunState::WaitingRisky { .. }),
            Decision::Continue,
        );
        let report = fixture.run(&plan(&["Bayar"])).await;
        assert_eq!(report.steps[0].status, StepStatus::Done);
        assert_eq!(
            fixture.seen.lock().unwrap().turns[1].1[0],
            CallResult::with_text("r", RISK_APPROVED)
        );

        // Tanpa izin, langkah dilewati dan tidak ada yang diketik.
        let mut fixture = Fixture::new(vec![risky()]);
        fixture.decide_when(
            |state| matches!(state, RunState::WaitingRisky { .. }),
            Decision::Skip,
        );
        let report = fixture.run(&plan(&["Bayar"])).await;
        assert_eq!(report.steps[0].status, StepStatus::Skipped);
        assert!(fixture.input.events().is_empty());
    }

    #[tokio::test]
    async fn stop_flag_ends_the_run_while_the_ai_is_thinking() {
        let mut fixture = Fixture::new(vec![turn(vec![("a", typing("abc"))]), done()]);
        let stop = fixture.stop.clone();
        fixture.on_turn = Some(Arc::new(move |count| {
            if count == 2 {
                stop.stop();
            }
        }));
        let report = fixture.run(&plan(&["Satu", "Dua"])).await;
        assert_eq!(report.outcome, RunOutcome::Stopped);
        let statuses: Vec<_> = report.steps.iter().map(|step| step.status).collect();
        assert_eq!(statuses, vec![StepStatus::Stopped]);
        assert_eq!(fixture.states().last(), Some(&RunState::Stopped));
        assert_eq!(fixture.seen.lock().unwrap().sessions, vec![1]);
    }

    #[tokio::test]
    async fn stop_during_countdown_never_touches_the_screen() {
        let mut fixture = Fixture::new(vec![]);
        fixture.stop.stop();
        let report = fixture.run(&plan(&["Satu"])).await;
        assert_eq!(report.outcome, RunOutcome::Stopped);
        assert_eq!(fixture.captures.load(Ordering::SeqCst), 0);
        assert!(fixture.seen.lock().unwrap().sessions.is_empty());
    }

    #[tokio::test]
    async fn stop_decision_while_waiting_ends_the_run() {
        let mut fixture = Fixture::new(vec![]);
        fixture.decide_when(|state| *state == RunState::WaitingSecret, Decision::Stop);
        let report = fixture.run(&plan(&["rahasia"])).await;
        assert_eq!(report.outcome, RunOutcome::Stopped);
        assert!(fixture.stop.is_stopped());
    }

    #[tokio::test]
    async fn token_limit_ends_the_session() {
        let mut fixture = Fixture::new(vec![
            turn(vec![("a", typing("abc"))]),
            turn(vec![("b", typing("def"))]),
            done(),
        ]);
        fixture.budget = Budget::new(2_000, None, None);
        let report = fixture.run(&plan(&["Satu", "Dua"])).await;
        assert_eq!(report.outcome, RunOutcome::Failed);
        assert_eq!(report.steps[0].status, StepStatus::Failed);
        assert_eq!(
            fixture.states().last(),
            Some(&RunState::Failed {
                error: AppError::with_detail(ErrorCode::PilotBudget, "tokens")
            })
        );
        // Giliran kedua melewati batas, jadi aksinya tidak dijalankan.
        assert_eq!(fixture.input.events().len(), 3);
    }

    #[tokio::test]
    async fn endless_turns_are_cut_off() {
        let script: Vec<_> = (0..MAX_TURNS_PER_STEP * 2)
            .map(|_| turn(vec![("w", CallKind::Actions(vec![Action::Wait { ms: 0 }]))]))
            .collect();
        let mut fixture = Fixture::new(script);
        fixture.decide_when(
            |state| matches!(state, RunState::WaitingFailed { .. }),
            Decision::Skip,
        );
        let report = fixture.run(&plan(&["Putar"])).await;
        assert_eq!(report.steps[0].status, StepStatus::Skipped);
        assert_eq!(
            fixture.seen.lock().unwrap().turns.len(),
            MAX_TURNS_PER_STEP * 2
        );
    }

    #[test]
    fn readiness_requires_provider_and_limits() {
        let plan = plan(&["Satu", "Dua"]);
        let mut settings = PilotSettings::default();
        assert_eq!(
            check_ready(&settings, &plan).unwrap_err(),
            AppError::missing_field("pilotProvider")
        );
        settings.provider = Some(PilotProviderId::Claude);
        assert_eq!(
            check_ready(&settings, &plan).unwrap_err(),
            AppError::missing_field("maxSteps")
        );
        settings.max_steps = Some(1);
        assert_eq!(
            check_ready(&settings, &plan).unwrap_err(),
            AppError::missing_field("tokenLimit")
        );
        settings.token_limit = Some(50_000);
        assert_eq!(
            check_ready(&settings, &plan).unwrap_err(),
            AppError::with_detail(ErrorCode::PilotPlan, "too_many_steps")
        );
        settings.max_steps = Some(2);
        let (ready, budget) = check_ready(&settings, &plan).unwrap();
        assert_eq!(ready.steps.len(), 2);
        assert_eq!(budget.token_limit(), 50_000);
    }
}
