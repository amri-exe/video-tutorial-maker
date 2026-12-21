import i18n from "i18next";
import { initReactI18next } from "react-i18next";

import en from "./en.json";
import id from "./id.json";

// Teks UI tidak ditulis di komponen; selalu lewat kunci di id.json dan en.json.
void i18n.use(initReactI18next).init({
  resources: { id: { translation: id }, en: { translation: en } },
  lng: "id",
  fallbackLng: "id",
  interpolation: { escapeValue: false },
});

export default i18n;
