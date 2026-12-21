<p align="center">
  <img src="assets/logo.svg" alt="J.A.R.V.I.S." width="860">
</p>

<p align="center">
  <b>Un asistente de IA personal para tu escritorio: conversa, escucha y hace cosas en tu ordenador.</b><br>
  Escrito en Rust. Funciona en Linux, Windows y macOS. Habla español e inglés.<br>
  <i>A personal desktop AI assistant in Rust. Bilingual (ES/EN). <a href="#english">English below ↓</a></i>
</p>

<p align="center">
  <img src="docs/screenshots/main.png" alt="Pantalla de bienvenida de J.A.R.V.I.S." width="100%">
</p>

---

## ✨ Qué hace

| | |
|---|---|
| 🧠 **Varios cerebros de IA** | **Claude** (Anthropic), **Ollama** (modelos locales), **OpenAI**, **Gemini**, **Groq**, **OpenRouter**, **DeepSeek**, **LM Studio** y cualquier API compatible con OpenAI. Se cambia en caliente desde el HUD. |
| 🗣️ **Voz** | Pulsar para hablar 🎤, **manos libres con la palabra "Jarvis"** 👂 y preguntas de seguimiento sin repetirla. Reconocimiento con Whisper (OpenAI, Groq, servidor local o **whisper.cpp integrado**). Síntesis con la voz del sistema, **Piper** (local), **OpenAI TTS** (acento de mayordomo británico) o **ElevenLabs**. Empieza a hablar mientras la respuesta todavía se está generando. |
| 🛠️ **Hace cosas** | 22 herramientas: ejecutar comandos, abrir apps/webs/archivos, buscar en la web y leer páginas, clima, capturas de pantalla con **visión**, portapapeles, música y volumen, temporizadores, notificaciones, leer/escribir archivos, procesos, bloquear/suspender/apagar, calculadora… |
| 🔌 **MCP** | Conecta cualquier servidor **Model Context Protocol** (GitHub, sistema de archivos, Home Assistant, navegadores, bases de datos…) y sus herramientas aparecen automáticamente. |
| 🧾 **Protocolos** | Macros con nombre al estilo *"Modo trabajo"* o *"Buenas noches"*: abrir cosas, ejecutar comandos, hablar, esperar y pedir pasos a la IA. Se lanzan con un clic o por voz. |
| 💾 **Memoria** | Recuerda datos sobre usted entre sesiones (`remember` / `recall`) y guarda la conversación. |
| 🛡️ **Seguro por defecto** | Las acciones sensibles (comandos, escribir archivos, abrir programas, leer claves, apagar…) piden **permiso** con un clic deliberado. Modos: confirmar, autónomo o solo lectura. |
| 🖥️ **Tres interfaces** | **HUD** gráfico animado, **chat de terminal** y **modo voz sin pantalla**. |

## 📸 Capturas

| Conversación | Permiso antes de actuar |
|---|---|
| ![Conversación](docs/screenshots/chat.png) | ![Permiso](docs/screenshots/confirm.png) |
| **Trabajando** | **En inglés** |
| ![Trabajando](docs/screenshots/working.png) | ![English](docs/screenshots/english.png) |

<sub>Capturas hechas con un modelo simulado, para poder reproducirlas sin claves API. Las herramientas sí se ejecutaron de verdad.</sub>

En el centro vive **Aurora**: una esfera de 1700 partículas envuelta en cintas de luz, dibujada en tiempo real. Respira en reposo (**menta y lila**), se agita con tu voz (**azul y rosa**), se vuelve **ámbar** al pensar o pedir permiso y **coral** si algo falla. El color base se elige en Ajustes.

## 🚀 Instalación

### Opción rápida: descargar binarios

Descargue el archivo de su sistema desde **[Releases](https://github.com/AstroSoftwareMoon/J.A.R.V.I.S/releases/latest)** (Linux x86_64, Windows x86_64 y macOS Apple Silicon / Intel), descomprímalo y siga en el [paso 3](#3-darle-un-cerebro).

* **Linux:** necesita `libasound2` y, en X11, `libxkbcommon-x11-0`.
* **macOS:** los binarios no están firmados: `xattr -dr com.apple.quarantine <carpeta>`.
* **Windows:** si SmartScreen avisa, pulse *Más información → Ejecutar de todas formas*.

### Opción completa: compilar desde el código

### 1. Requisitos

* **Rust** 1.88 o superior → <https://rustup.rs>
* **Linux** (Debian/Ubuntu): `sudo apt install build-essential pkg-config libasound2-dev`
  * Opcional para sacarle todo el partido: `espeak-ng` (voz), `playerctl` (música), `libnotify-bin` (notificaciones), `grim` o `gnome-screenshot`/`scrot` (capturas).
* **Windows** y **macOS**: no hace falta nada más.

### 2. Compilar

```bash
git clone https://github.com/AstroSoftwareMoon/J.A.R.V.I.S.git
cd J.A.R.V.I.S
cargo build --release
```

Los ejecutables quedan en `target/release/`:

* `jarvis`: HUD, chat, voz y utilidades (ver abajo).
* `jarvis-hud`: abre solo el HUD. En Windows no muestra ventana de consola.

Reconocimiento de voz **100 % local** (necesita `cmake` y `clang`):

```bash
cargo build --release --features local-whisper
```

### 3. Darle un cerebro

Configure al menos un proveedor. Lo más cómodo es usar variables de entorno:

```bash
# Claude
export ANTHROPIC_API_KEY="sk-ant-..."

# O bien, 100 % local y gratis con Ollama
ollama pull llama3.2        # o qwen3, mistral, llava (visión)…
jarvis --provider ollama
```

En Windows (PowerShell): `setx ANTHROPIC_API_KEY "sk-ant-..."`.

Para la voz en la nube con Whisper: `OPENAI_API_KEY`, o `GROQ_API_KEY` (rápido y con plan gratuito; selecciónelo en **Ajustes → Voz → Groq**).

Compruebe que todo está listo:

```bash
jarvis doctor
```

## 🎮 Uso

```bash
jarvis                         # HUD gráfico
jarvis chat                    # chat en la terminal
jarvis voice                   # manos libres: diga "Jarvis, ¿qué tiempo hace?"
jarvis ask "¿Cuánto espacio libre me queda?"
jarvis ask --screenshot "¿Qué error hay en mi pantalla?"
jarvis ask -i foto.jpg "Describe esta imagen"
jarvis say "Buenos días, señor"
jarvis models --provider ollama
jarvis config edit             # abrir config.toml
jarvis -p claude-haiku -l en chat   # proveedor e idioma para esta sesión
```

**En el HUD:** `Enter` envía · `Esc` detiene · `Ctrl/Cmd + M` pulsar para hablar · arrastre imágenes a la ventana para adjuntarlas · 📷 adjunta una captura de pantalla.

**Ejemplos de órdenes:**

* «Jarvis, haz un diagnóstico completo del sistema»
* «Pon música y sube el volumen al 70 %»
* «Recuérdame en 20 minutos que saque la pizza»
* «Busca las últimas noticias sobre fusión nuclear y resúmelas»
* «¿Qué hay en mi pantalla?» (usa visión)
* «Crea un archivo `~/notas/ideas.md` con tres ideas para el fin de semana»
* «Recuerda que mi café favorito es el espresso doble»
* «Activa el protocolo Buenas noches»

**Comandos del chat de terminal:** `/provider`, `/model`, `/models`, `/lang es|en`, `/voice on|off`, `/listen`, `/image <ruta>`, `/screenshot`, `/protocol`, `/memory`, `/tools`, `/clear`, `/exit`.

## ⚙️ Configuración

`jarvis config path` muestra dónde está el archivo (se crea en el primer arranque):

| Sistema | Ruta |
|---|---|
| Linux | `~/.config/jarvis/config.toml` |
| macOS | `~/Library/Application Support/dev.jarvis.jarvis/config.toml` |
| Windows | `%APPDATA%\jarvis\jarvis\config\config.toml` |

Casi todo se puede cambiar desde **⚙ Ajustes** en el HUD. Hay un ejemplo comentado en [`config.example.toml`](config.example.toml). Algunos fragmentos:

```toml
language = "es"            # es | en
user_title = "señor"       # cómo le llama J.A.R.V.I.S.
location = "Madrid"        # para el clima
active_provider = "claude"
autonomy = "confirm"       # confirm | auto | readonly

[providers.claude]
kind = "anthropic"
model = "claude-opus-5-6"     # también claude-sonnet-5-6 y claude-haiku-5-5 (rápido y barato)
api_key_env = "ANTHROPIC_API_KEY"
effort = "medium"             # low | medium | high | xhigh | max

[providers.ollama]
kind = "ollama"
model = "llama3.2"
base_url = "http://localhost:11434"

[voice]
tts_engine = "openai"      # system | openai | elevenlabs | piper | none
openai_tts_voice = "onyx"
stt_base_url = "https://api.groq.com/openai/v1"
stt_model = "whisper-large-v3-turbo"
stt_api_key_env = "GROQ_API_KEY"

[[protocols]]
name = "Modo fiesta"
triggers = ["party mode", "fiesta en casa"]
actions = [
  { type = "say",  text = "Modo fiesta activado." },
  { type = "open", target = "https://open.spotify.com" },
  { type = "ask",  prompt = "Sube el volumen al 80 % con media_control." },
]

[[mcp_servers]]
name = "files"
command = "npx"
args = ["-y", "@modelcontextprotocol/server-filesystem", "/home/usuario/Documentos"]
```

### Voces recomendadas

| Motor | Calidad | Coste | Notas |
|---|---|---|---|
| `system` | ★★ | Gratis | macOS usa *Daniel* (británico) o *Jorge*; Windows usa SAPI; Linux usa espeak-ng. |
| `piper` | ★★★★ | Gratis, local | Descargue un modelo `.onnx` (p. ej. `es_ES-davefx-medium`, `en_GB-alan-medium`) y configure `piper_model_es/en`. |
| `openai` | ★★★★★ | De pago | `gpt-4o-mini-tts` permite pedir *"acento de mayordomo británico, sereno"*. |
| `elevenlabs` | ★★★★★ | De pago | Voces multilingües muy naturales. |

## 🏗️ Arquitectura

```mermaid
flowchart LR
  subgraph App["jarvis-app"]
    HUD["HUD egui"] --- CLI["Chat de terminal"] --- VOICE["Modo voz"]
  end
  subgraph Core["jarvis-core"]
    AG["Agente<br/>(bucle de herramientas)"]
    LLM["Proveedores<br/>Anthropic · OpenAI-compat · Ollama"]
    TOOLS["22 herramientas + MCP"]
    MEM["Memoria y protocolos"]
  end
  subgraph Voz["jarvis-voice"]
    STT["Micrófono + VAD + Whisper"]
    TTS["TTS por frases<br/>Sistema · Piper · OpenAI · ElevenLabs"]
  end
  App --> AG
  AG <--> LLM
  AG <--> TOOLS
  AG <--> MEM
  App <--> STT
  App <--> TTS
```

* **`jarvis-core`**: agente con *streaming* y llamadas a herramientas nativas para los tres tipos de API, visión, memoria, protocolos, cliente MCP y telemetría.
* **`jarvis-voice`**: captura con `cpal`, detección de voz con calibración del ruido ambiente, filtro de alucinaciones de Whisper, palabra clave, troceado por frases y reproducción interrumpible.
* **`jarvis-app`**: HUD con `egui` (gráficos en tiempo real, iconos propios y fuentes incluidas), CLI con `rustyline` y `clap`.

```bash
cargo test --workspace     # tests de parsers de streaming, voz, memoria, config…
```

## 🔒 Seguridad y privacidad

* Por defecto J.A.R.V.I.S. **pide permiso** antes de ejecutar comandos, escribir archivos, cerrar procesos, abrir programas o archivos locales, leer archivos ocultos o con pinta de contener claves, y apagar el equipo.
* Los protocolos que usted escribe en su configuración se ejecutan sin preguntar: revíselos antes de copiar los de otra persona.
* Las claves se leen de variables de entorno. Si las guarda en el archivo, en Linux y macOS solo su usuario puede leerlo.
* Con Ollama, Piper y `--features local-whisper` **nada sale de su ordenador**.
* Las capturas de pantalla solo se envían al proveedor de IA que usted haya configurado.

---

<a name="english"></a>
## 🇬🇧 English

**J.A.R.V.I.S.** is a cross-platform (Linux / Windows / macOS) desktop AI assistant written in Rust, with a living, animated interface, voice control and the ability to act on your computer.

**Highlights**

* **Any brain:** Claude, Ollama (local), OpenAI, Gemini, Groq, OpenRouter, DeepSeek, LM Studio or any OpenAI-compatible API, switchable live.
* **Voice:** push-to-talk, hands-free wake word **"Jarvis"**, follow-up questions, Whisper STT (cloud, local server or embedded whisper.cpp), TTS through the OS, Piper, OpenAI or ElevenLabs. Speech starts while the reply is still streaming.
* **Actions:** 22 built-in tools (shell, apps/URLs, web search and page reading, weather, screenshots with vision, clipboard, media and volume, timers, notifications, files, processes, power, calculator) plus any **MCP** server.
* **Protocols** (named macros), **long-term memory**, and **authorization prompts** for sensitive actions.
* **Bilingual:** the UI and the persona speak Spanish and English. Switch with the `ES | EN` toggle or `--lang en`.

**Quick start**

```bash
# Linux: sudo apt install build-essential pkg-config libasound2-dev
cargo build --release
export ANTHROPIC_API_KEY=sk-ant-...        # or: ollama pull llama3.2 && jarvis -p ollama
./target/release/jarvis doctor
./target/release/jarvis --lang en          # HUD
./target/release/jarvis --lang en chat     # terminal
./target/release/jarvis --lang en voice    # "Jarvis, what's the weather like?"
```

See [`config.example.toml`](config.example.toml) for every option.

---

<sub>Proyecto personal e independiente. Interfaz, icono y gráficos originales. Fuentes Michroma y Be Vietnam Pro bajo licencia SIL OFL (ver <code>assets/fonts</code>). Código bajo licencia MIT.<br>
Independent personal project with original interface, icon and artwork. Fonts under the SIL Open Font License. Code under the MIT license.</sub>
