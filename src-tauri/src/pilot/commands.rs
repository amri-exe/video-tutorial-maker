//! Perintah Mode Otomatis yang dipanggil tampilan.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::providers::pilot::{self as provider, PilotProvider};
use crate::secrets::{self, SecretId};
use crate::settings::{self, PilotProviderId, Settings};

use super::action::Key;
use super::engine::{check_ready, Decision, Engine, NoRecorder, RunState, Status, Timing};
use super::hands::{Hands, ThreadSleeper};
use super::plan::{Plan, PlanInput};
use super::platform::{self, Devices};
use super::report::RunReport;
use super::safety::{in_stop_corner, Budget, StopFlag, Usage};

pub const STATUS_EVENT: &str = "pilot://status";
const MAIN_WINDOW: &str = "main";
const STATUS_WINDOW: &str = "pilot-status";
const STATUS_WINDOW_SIZE: (f64, f64) = (380.0, 170.0);
const WATCH_INTERVAL: Duration = Duration::from_millis(15);

struct RunHandle {
    stop: StopFlag,
    decisions: UnboundedSender<Decision>,
}

/// Keadaan Mode Otomatis yang dibagi antar perintah.
#[derive(Default)]
pub struct PilotState {
    run: Mutex<Option<RunHandle>>,
    status: Mutex<Option<Status>>,
    report: Mutex<Option<RunReport>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanReply {
    pub plan: Plan,
    pub usage: Usage,
}

fn data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|_| AppError::new(ErrorCode::Io))
}

fn secret_of(id: PilotProviderId) -> SecretId {
    match id {
        PilotProviderId::Claude => SecretId::Claude,
        PilotProviderId::Openai => SecretId::Openai,
    }
}

fn build_provider(app: &AppHandle) -> AppResult<(Settings, Box<dyn PilotProvider>)> {
    let dir = data_dir(app)?;
    let settings = settings::load(&dir)?;
    let id = settings
        .pilot
        .provider
        .ok_or_else(|| AppError::missing_field("pilotProvider"))?;
    let api_key = secrets::require(&dir, secret_of(id))?;
    let provider = provider::build(id, &settings, api_key)?;
    Ok((settings, provider))
}

/// AI menyusun rencana dari topik atau dari langkah tulisan pengguna.
/// Rencana belum dijalankan: pengguna meninjau dan menyetujuinya dulu.
#[tauri::command]
pub async fn pilot_rencana_susun(app: AppHandle, masukan: PlanInput) -> AppResult<PlanReply> {
    let input = masukan.normalized()?;
    let (settings, provider) = build_provider(&app)?;
    let (plan, usage) = provider
        .make_plan(&input, settings.general.language)
        .await?;
    Ok(PlanReply { plan, usage })
}

/// Menjalankan rencana yang sudah disetujui. Perintah ini kembali segera;
/// kemajuan dikirim lewat event `pilot://status`.
#[tauri::command]
pub async fn pilot_jalankan(
    app: AppHandle,
    state: State<'_, PilotState>,
    rencana: Plan,
) -> AppResult<()> {
    let (settings, provider) = build_provider(&app)?;
    let (plan, budget) = check_ready(&settings.pilot, &rencana)?;
    let devices = platform::devices()?;

    let stop = StopFlag::new();
    let (decisions, receiver) = unbounded_channel();
    {
        let mut run = state.run.lock().unwrap();
        if run.is_some() {
            return Err(AppError::new(ErrorCode::PilotBusy));
        }
        *run = Some(RunHandle {
            stop: stop.clone(),
            decisions: decisions.clone(),
        });
    }
    *state.report.lock().unwrap() = None;

    tauri::async_runtime::spawn(async move {
        let session = Session {
            app: app.clone(),
            settings,
            provider,
            plan,
            budget,
            devices,
            stop,
        };
        let report = session.run(receiver, decisions).await;
        let state = app.state::<PilotState>();
        *state.report.lock().unwrap() = Some(report);
        *state.run.lock().unwrap() = None;
    });
    Ok(())
}

/// Keputusan pengguna saat pilot menunggu: lanjut, ulangi, lewati, atau berhenti.
#[tauri::command]
pub fn pilot_keputusan(state: State<'_, PilotState>, keputusan: Decision) -> AppResult<()> {
    let run = state.run.lock().unwrap();
    let handle = run
        .as_ref()
        .ok_or_else(|| AppError::new(ErrorCode::PilotIdle))?;
    if keputusan == Decision::Stop {
        handle.stop.stop();
    }
    handle
        .decisions
        .send(keputusan)
        .map_err(|_| AppError::new(ErrorCode::PilotIdle))
}

/// Henti darurat dari tombol di layar. Sama dengan F8.
#[tauri::command]
pub fn pilot_hentikan(state: State<'_, PilotState>) -> AppResult<()> {
    if let Some(handle) = state.run.lock().unwrap().as_ref() {
        handle.stop.stop();
    }
    Ok(())
}

/// Keadaan terakhir, untuk jendela yang baru dibuka.
#[tauri::command]
pub fn pilot_status(state: State<'_, PilotState>) -> Option<Status> {
    state.status.lock().unwrap().clone()
}

/// Laporan sesi terakhir (langkah, bagian yang dipotong dan diburamkan, pemakaian).
#[tauri::command]
pub fn pilot_laporan(state: State<'_, PilotState>) -> Option<RunReport> {
    state.report.lock().unwrap().clone()
}

struct Session {
    app: AppHandle,
    settings: Settings,
    provider: Box<dyn PilotProvider>,
    plan: Plan,
    budget: Budget,
    devices: Devices,
    stop: StopFlag,
}

impl Session {
    async fn run(
        self,
        receiver: tokio::sync::mpsc::UnboundedReceiver<Decision>,
        decisions: UnboundedSender<Decision>,
    ) -> RunReport {
        let Session {
            app,
            settings,
            provider,
            plan,
            budget,
            devices,
            stop,
        } = self;

        // Jendela aplikasi disembunyikan supaya tidak terekam dan tidak terlihat AI.
        if let Some(main) = app.get_webview_window(MAIN_WINDOW) {
            let _ = main.minimize();
        }
        open_status_window(&app);

        let watching = Arc::new(AtomicBool::new(true));
        let waiting = Arc::new(AtomicBool::new(false));
        spawn_watcher(watching.clone(), waiting.clone(), stop.clone(), decisions);

        let mut screen = devices.screen;
        let mut hands = Hands::new(
            devices.input,
            Box::new(ThreadSleeper),
            stop.clone(),
            settings.pilot.mouse_speed,
            settings.pilot.typing_cps,
        );
        let mut recorder = NoRecorder;
        let emit_app = app.clone();
        let emit = move |status: Status| {
            waiting.store(
                matches!(
                    status.state,
                    RunState::WaitingSecret
                        | RunState::WaitingRisky { .. }
                        | RunState::WaitingFailed { .. }
                ),
                Ordering::SeqCst,
            );
            *emit_app.state::<PilotState>().status.lock().unwrap() = Some(status.clone());
            let _ = emit_app.emit(STATUS_EVENT, &status);
        };
        let started = Instant::now();
        let engine = Engine {
            provider: provider.as_ref(),
            screen: screen.as_mut(),
            hands: &mut hands,
            recorder: &mut recorder,
            budget,
            stop,
            decisions: receiver,
            emit: &emit,
            clock: Box::new(move || started.elapsed().as_millis() as u64),
            timing: Timing::default(),
        };
        let report = engine.run(&plan).await;
        watching.store(false, Ordering::SeqCst);

        save_report(&app, &plan, &report);
        if let Some(window) = app.get_webview_window(STATUS_WINDOW) {
            let _ = window.close();
        }
        if let Some(main) = app.get_webview_window(MAIN_WINDOW) {
            let _ = main.unminimize();
            let _ = main.set_focus();
        }
        report
    }
}

/// Bilah status kecil di pojok kanan bawah. Tidak ikut terekam dan tidak
/// terlihat di screenshot (Windows 10 versi 2004 ke atas).
fn open_status_window(app: &AppHandle) {
    if app.get_webview_window(STATUS_WINDOW).is_some() {
        return;
    }
    let (width, height) = STATUS_WINDOW_SIZE;
    let mut builder = WebviewWindowBuilder::new(
        app,
        STATUS_WINDOW,
        WebviewUrl::App("index.html?view=pilot-status".into()),
    )
    .title("Pilot")
    .inner_size(width, height)
    .resizable(false)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .content_protected(true);
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor();
        let size = monitor.size();
        let margin = 24.0;
        builder = builder.position(
            f64::from(size.width) / scale - width - margin,
            f64::from(size.height) / scale - height - margin - 48.0,
        );
    }
    let _ = builder.build();
}

/// Mengawasi F8 (henti darurat), F9 (lanjut saat menunggu), dan mouse di
/// pojok kiri atas. Jalan di thread sendiri, jadi tetap tanggap saat AI berpikir.
fn spawn_watcher(
    watching: Arc<AtomicBool>,
    waiting: Arc<AtomicBool>,
    stop: StopFlag,
    decisions: UnboundedSender<Decision>,
) {
    std::thread::spawn(move || {
        let mut f9_was_down = platform::key_down(Key::F9);
        while watching.load(Ordering::SeqCst) && !stop.is_stopped() {
            if platform::key_down(Key::F8) {
                stop.stop();
                break;
            }
            if platform::cursor().is_some_and(|point| in_stop_corner(point.x, point.y)) {
                stop.stop();
                break;
            }
            let f9_down = platform::key_down(Key::F9);
            if f9_down && !f9_was_down && waiting.load(Ordering::SeqCst) {
                let _ = decisions.send(Decision::Continue);
            }
            f9_was_down = f9_down;
            std::thread::sleep(WATCH_INTERVAL);
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SavedSession<'a> {
    plan: &'a Plan,
    report: &'a RunReport,
}

/// Menyimpan rencana dan laporan sesi ke `pilot/sesi-<waktu>.json` di folder
/// data aplikasi. Bagian ekspor membacanya. Tidak memuat screenshot atau ketikan.
fn save_report(app: &AppHandle, plan: &Plan, report: &RunReport) {
    let Ok(dir) = data_dir(app) else { return };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    if let Ok(text) = serde_json::to_string_pretty(&SavedSession { plan, report }) {
        let _ = settings::write_atomic(&dir.join("pilot"), &format!("sesi-{stamp}.json"), &text);
    }
}
