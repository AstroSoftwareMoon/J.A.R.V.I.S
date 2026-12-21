<p align="center">
  <img src="assets/logo.svg" alt="J.A.R.V.I.S." width="820">
</p>

<p align="center">
  <b>Un asistente de IA personal de escritorio, inspirado en el mayordomo digital de cierto inventor genio.</b><br>
  Escrito en Rust. Funciona en Linux, Windows y macOS. Habla español e inglés.<br>
  <i>A personal desktop AI assistant in Rust. Bilingual (ES/EN). <a href="#english">English below ↓</a></i>
</p>

<p align="center">
  <img src="docs/screenshots/main.png" alt="HUD de J.A.R.V.I.S." width="100%">
</p>

---

## ✨ Qué hace

| | |
|---|---|
| 🧠 **Varios cerebros de IA** | **Claude** (Anthropic), **Ollama** (modelos locales), **OpenAI**, **Gemini**, **Groq**, **OpenRouter**, **DeepSeek**, **LM Studio** y cualquier API compatible con OpenAI. Se cambia en caliente desde el HUD. |
| 🗣️ **Voz** | Pulsar para hablar 🎤, **manos libres con la palabra "Jarvis"** 👂 y preguntas de seguimiento sin repetirla. Reconocimiento con Whisper (OpenAI, Groq, servidor local o **whisper.cpp integrado**). Síntesis con la voz del sistema, **Piper** (local), **OpenAI TTS** (acento de mayordomo británico) o **ElevenLabs**. Empieza a hablar mientras la respuesta todavía se está generando. |
| 🛠️ **Hace cosas** | 22 herramientas: ejecutar comandos, abrir apps/webs/archivos, buscar en la web y leer páginas, clima, capturas de pantalla con **visión**, portapapeles, música y volumen, temporizadores, notificaciones, leer/escribir archivos, procesos, bloquear/suspender/apagar, calculadora… |
| 🔌 **MCP** | Conecta cualquier servidor **Model Context Protocol** (GitHub, sistema de archivos, Home Assistant, navegadores, bases de datos…) y sus herramientas aparecen automáticamente. |
| 🧾 **Protocolos** | Macros con nombre al estilo *"House Party Protocol"*: abrir cosas, ejecutar comandos, hablar, esperar y pedir pasos a la IA. Se lanzan con un clic o por voz. |
| 💾 **Memoria** | Recuerda datos sobre usted entre sesiones (`remember` / `recall`) y guarda la conversación. |
| 🛡️ **Seguro por defecto** | Las acciones sensibles (shell, escribir archivos, apagar…) piden **autorización**. Modos: confirmar, autónomo o solo lectura. |
| 🖥️ **Tres interfaces** | **HUD** gráfico animado, **chat de terminal** y **modo voz sin pantalla**. |

## 📸 Capturas

| Arranque | Autorización de acciones |
|---|---|
| ![Arranque](docs/screenshots/boot.png) | ![Autorización](docs/screenshots/confirm.png) |
| **Ajustes y proveedores de IA** | **Interfaz en inglés** |
| ![Ajustes](docs/screenshots/settings.png) | ![English](docs/screenshots/english.png) |

<sub>Las capturas se tomaron con un modelo de prueba local para poder reproducirlas sin claves API; las herramientas (diagnóstico, calculadora, comando) se ejecutaron de verdad.</sub>

El HUD está dibujado entero con vectores (sin imágenes): un reactor animado con resplandor que cambia de color según el estado (**cian** en espera, **verde** escuchando, **ámbar** pensando o actuando, **rojo** error), telemetría en vivo (CPU por núcleo, RAM, disco, red, temperatura), registro de actividad, memoria y protocolos.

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
# Claude (recomendado)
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
jarvis -p claude-opus -l en chat   # proveedor e idioma para esta sesión
```

**En el HUD:** `Enter` envía · `Esc` detiene · `Ctrl/Cmd + M` pulsar para hablar · arrastre imágenes a la ventana para adjuntarlas · 📷 adjunta una captura de pantalla.

**Ejemplos de órdenes:**

* «Jarvis, haz un diagnóstico completo del sistema»
* «Pon música y sube el volumen al 70 %»
* «Recuérdame en 20 minutos que saque la pizza»
* «Busca las últimas noticias sobre fusión nuclear y resúmelas»
* «¿Qué hay en mi pantalla?» (usa visión)
* «Crea un archivo `~/notas/ideas.md` con tres ideas para un traje nuevo»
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
model = "claude-sonnet-5-5"
api_key_env = "ANTHROPIC_API_KEY"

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
name = "House Party"
triggers = ["house party", "fiesta en casa"]
actions = [
  { type = "say",  text = "Protocolo House Party activado." },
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
* **`jarvis-app`**: HUD con `egui` (gráficos vectoriales y fuentes Orbitron/Rajdhani incluidas), CLI con `rustyline` y `clap`.

```bash
cargo test --workspace     # tests de parsers de streaming, voz, memoria, config…
```

## 🔒 Seguridad y privacidad

* Por defecto J.A.R.V.I.S. **pide permiso** antes de ejecutar comandos, escribir archivos, matar procesos, lanzar programas o apagar el equipo.
* Las claves se leen de variables de entorno. No hace falta guardarlas en el archivo.
* Con Ollama, Piper y `--features local-whisper` **nada sale de su ordenador**.
* Las capturas de pantalla solo se envían al proveedor de IA que usted haya configurado.

---

<a name="english"></a>
## 🇬🇧 English

**J.A.R.V.I.S.** is a cross-platform (Linux / Windows / macOS) desktop AI assistant written in Rust, with an animated arc-reactor HUD, voice control and the ability to act on your computer.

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

<sub>Proyecto de fans sin ánimo de lucro, sin relación con Marvel ni Disney. "J.A.R.V.I.S." se usa como homenaje. Fuentes Orbitron y Rajdhani bajo licencia SIL OFL (ver `assets/fonts`). Código bajo licencia MIT.<br>
Non-commercial fan project, not affiliated with Marvel or Disney. Fonts under the SIL Open Font License. Code under the MIT license.</sub>
