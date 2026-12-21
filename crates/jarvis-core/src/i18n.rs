//! Bilingual (Spanish / English) strings for every front-end.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Es,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Es => "es",
            Lang::En => "en",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::Es => "Español",
            Lang::En => "English",
        }
    }

    pub fn toggle(self) -> Lang {
        match self {
            Lang::Es => Lang::En,
            Lang::En => Lang::Es,
        }
    }

    pub fn parse(s: &str) -> Option<Lang> {
        match s.trim().to_lowercase().as_str() {
            "es" | "esp" | "spanish" | "español" | "espanol" => Some(Lang::Es),
            "en" | "eng" | "english" | "inglés" | "ingles" => Some(Lang::En),
            _ => None,
        }
    }

    /// Default form of address, very much in the style of a certain AI butler.
    pub fn default_title(self) -> &'static str {
        match self {
            Lang::Es => "señor",
            Lang::En => "sir",
        }
    }
}

/// Translate a UI key. Unknown keys are returned untouched so missing
/// translations are obvious but never crash.
pub fn tr(lang: Lang, key: &'static str) -> &'static str {
    use Lang::*;
    match (key, lang) {
        // --- Status ---
        ("status.online", Es) => "EN LÍNEA",
        ("status.online", En) => "ONLINE",
        ("status.idle", Es) => "EN ESPERA",
        ("status.idle", En) => "STANDING BY",
        ("status.listening", Es) => "ESCUCHANDO",
        ("status.listening", En) => "LISTENING",
        ("status.transcribing", Es) => "PROCESANDO VOZ",
        ("status.transcribing", En) => "TRANSCRIBING",
        ("status.thinking", Es) => "PENSANDO",
        ("status.thinking", En) => "THINKING",
        ("status.speaking", Es) => "HABLANDO",
        ("status.speaking", En) => "SPEAKING",
        ("status.acting", Es) => "EJECUTANDO",
        ("status.acting", En) => "EXECUTING",
        ("status.error", Es) => "ERROR",
        ("status.error", En) => "ERROR",
        ("status.waiting_wake", Es) => "ESPERANDO \"JARVIS\"",
        ("status.waiting_wake", En) => "AWAITING \"JARVIS\"",

        // --- Panels ---
        ("panel.telemetry", Es) => "TELEMETRÍA",
        ("panel.telemetry", En) => "TELEMETRY",
        ("panel.activity", Es) => "REGISTRO DE ACTIVIDAD",
        ("panel.activity", En) => "ACTIVITY LOG",
        ("panel.protocols", Es) => "PROTOCOLOS",
        ("panel.protocols", En) => "PROTOCOLS",
        ("panel.memory", Es) => "MEMORIA",
        ("panel.memory", En) => "MEMORY",
        ("panel.ai_core", Es) => "NÚCLEO IA",
        ("panel.ai_core", En) => "AI CORE",
        ("panel.tools", Es) => "HERRAMIENTAS",
        ("panel.tools", En) => "TOOLS",

        // --- Telemetry ---
        ("tele.cpu", Es) => "CPU",
        ("tele.cpu", En) => "CPU",
        ("tele.ram", Es) => "RAM",
        ("tele.ram", En) => "RAM",
        ("tele.disk", Es) => "DISCO",
        ("tele.disk", En) => "DISK",
        ("tele.net", Es) => "RED",
        ("tele.net", En) => "NETWORK",
        ("tele.uptime", Es) => "Tiempo activo",
        ("tele.uptime", En) => "Uptime",
        ("tele.host", Es) => "Equipo",
        ("tele.host", En) => "Host",
        ("tele.procs", Es) => "Procesos",
        ("tele.procs", En) => "Processes",
        ("tele.temp", Es) => "Temperatura",
        ("tele.temp", En) => "Temperature",

        // --- Input / buttons ---
        ("input.hint", Es) => "Escriba una orden, señor…",
        ("input.hint", En) => "Type a command, sir…",
        ("btn.send", Es) => "ENVIAR",
        ("btn.send", En) => "SEND",
        ("btn.stop", Es) => "DETENER",
        ("btn.stop", En) => "STOP",
        ("btn.mic", Es) => "Hablar (pulsar para hablar)",
        ("btn.mic", En) => "Talk (push to talk)",
        ("btn.handsfree", Es) => "Manos libres (palabra clave \"Jarvis\")",
        ("btn.handsfree", En) => "Hands-free (wake word \"Jarvis\")",
        ("btn.screenshot", Es) => "Adjuntar captura de pantalla",
        ("btn.screenshot", En) => "Attach screenshot",
        ("btn.voice_out", Es) => "Respuesta por voz",
        ("btn.voice_out", En) => "Spoken replies",
        ("btn.settings", Es) => "Ajustes",
        ("btn.settings", En) => "Settings",
        ("btn.clear", Es) => "Nueva conversación",
        ("btn.clear", En) => "New conversation",
        ("btn.save", Es) => "Guardar",
        ("btn.save", En) => "Save",
        ("btn.cancel", Es) => "Cancelar",
        ("btn.cancel", En) => "Cancel",
        ("btn.allow", Es) => "Autorizar",
        ("btn.allow", En) => "Authorize",
        ("btn.deny", Es) => "Denegar",
        ("btn.deny", En) => "Deny",
        ("btn.fetch_models", Es) => "Consultar modelos",
        ("btn.fetch_models", En) => "Fetch models",
        ("btn.run", Es) => "Ejecutar",
        ("btn.run", En) => "Run",

        // --- Confirm dialog ---
        ("confirm.title", Es) => "AUTORIZACIÓN REQUERIDA",
        ("confirm.title", En) => "AUTHORIZATION REQUIRED",
        ("confirm.body", Es) => "J.A.R.V.I.S. solicita permiso para ejecutar una acción sensible:",
        ("confirm.body", En) => "J.A.R.V.I.S. requests permission to perform a sensitive action:",

        // --- Settings ---
        ("set.general", Es) => "General",
        ("set.general", En) => "General",
        ("set.providers", Es) => "Proveedores IA",
        ("set.providers", En) => "AI providers",
        ("set.voice", Es) => "Voz",
        ("set.voice", En) => "Voice",
        ("set.language", Es) => "Idioma",
        ("set.language", En) => "Language",
        ("set.title", Es) => "Tratamiento (señor, señora, jefe…)",
        ("set.title", En) => "Form of address (sir, ma'am, boss…)",
        ("set.name", Es) => "Su nombre",
        ("set.name", En) => "Your name",
        ("set.location", Es) => "Ubicación (para el clima)",
        ("set.location", En) => "Location (for weather)",
        ("set.autonomy", Es) => "Autonomía",
        ("set.autonomy", En) => "Autonomy",
        ("set.instructions", Es) => "Instrucciones personalizadas",
        ("set.instructions", En) => "Custom instructions",
        ("set.active", Es) => "Proveedor activo",
        ("set.active", En) => "Active provider",
        ("set.model", Es) => "Modelo",
        ("set.model", En) => "Model",
        ("set.base_url", Es) => "URL base",
        ("set.base_url", En) => "Base URL",
        ("set.api_key", Es) => "Clave API (vacío = usar variable de entorno)",
        ("set.api_key", En) => "API key (empty = use environment variable)",
        ("set.api_key_env", Es) => "Variable de entorno de la clave",
        ("set.api_key_env", En) => "API key environment variable",
        ("set.tts", Es) => "Motor de síntesis de voz",
        ("set.tts", En) => "Text-to-speech engine",
        ("set.stt", Es) => "Reconocimiento de voz (Whisper)",
        ("set.stt", En) => "Speech recognition (Whisper)",
        ("set.wake", Es) => "Palabra de activación",
        ("set.wake", En) => "Wake word",
        ("set.rate", Es) => "Velocidad de voz",
        ("set.rate", En) => "Speech rate",
        ("set.vad", Es) => "Sensibilidad del micrófono (umbral)",
        ("set.vad", En) => "Microphone sensitivity (threshold)",
        ("set.saved", Es) => "Configuración guardada.",
        ("set.saved", En) => "Settings saved.",
        ("set.config_file", Es) => "Archivo de configuración",
        ("set.config_file", En) => "Configuration file",

        // --- Misc ---
        ("misc.you", Es) => "USTED",
        ("misc.you", En) => "YOU",
        ("misc.jarvis", Es) => "J.A.R.V.I.S.",
        ("misc.jarvis", En) => "J.A.R.V.I.S.",
        ("misc.system", Es) => "SISTEMA",
        ("misc.system", En) => "SYSTEM",
        ("misc.reminder", Es) => "Recordatorio",
        ("misc.reminder", En) => "Reminder",
        ("misc.no_memories", Es) => "Sin recuerdos guardados.",
        ("misc.no_memories", En) => "No memories stored.",
        ("misc.tool_running", Es) => "Ejecutando",
        ("misc.tool_running", En) => "Running",
        ("misc.denied", Es) => "Acción denegada por el usuario.",
        ("misc.denied", En) => "Action denied by the user.",
        ("misc.heard", Es) => "Oído",
        ("misc.heard", En) => "Heard",
        ("misc.yes_sir", Es) => "¿Sí, señor?",
        ("misc.yes_sir", En) => "Yes, sir?",
        ("misc.screenshot_attached", Es) => "Captura de pantalla adjunta.",
        ("misc.screenshot_attached", En) => "Screenshot attached.",
        ("misc.attachments", Es) => "Adjuntos",
        ("misc.attachments", En) => "Attachments",

        // --- Boot sequence ---
        ("boot.core", Es) => "Inicializando núcleo J.A.R.V.I.S.",
        ("boot.core", En) => "Initializing J.A.R.V.I.S. core",
        ("boot.provider", Es) => "Enlace neuronal con proveedor de IA",
        ("boot.provider", En) => "Neural link to AI provider",
        ("boot.audio", Es) => "Calibrando sensores de audio",
        ("boot.audio", En) => "Calibrating audio sensors",
        ("boot.tools", Es) => "Cargando módulos de acción",
        ("boot.tools", En) => "Loading action modules",
        ("boot.memory", Es) => "Recuperando memoria a largo plazo",
        ("boot.memory", En) => "Restoring long-term memory",
        ("boot.protocols", Es) => "Protocolos disponibles",
        ("boot.protocols", En) => "Protocols available",
        ("boot.ready", Es) => "Todos los sistemas operativos.",
        ("boot.ready", En) => "All systems operational.",

        (k, _) => k,
    }
}

/// Greeting that depends on the local hour.
pub fn greeting(lang: Lang, hour: u32, title: &str) -> String {
    match lang {
        Lang::Es => {
            let g = match hour {
                5..=11 => "Buenos días",
                12..=19 => "Buenas tardes",
                _ => "Buenas noches",
            };
            format!("{g}, {title}. Todos los sistemas están operativos. ¿En qué puedo ayudarle?")
        }
        Lang::En => {
            let g = match hour {
                5..=11 => "Good morning",
                12..=17 => "Good afternoon",
                _ => "Good evening",
            };
            format!("{g}, {title}. All systems are online. How may I assist you?")
        }
    }
}
