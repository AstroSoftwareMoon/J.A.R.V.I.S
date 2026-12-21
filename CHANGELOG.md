# Changelog

Todas las versiones notables de J.A.R.V.I.S. / All notable changes to J.A.R.V.I.S.
El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa [SemVer](https://semver.org/lang/es/).

## [1.0.0] - 2026-12-21

Primera versión pública. / First public release.

### Añadido / Added
- **Interfaz gráfica** (egui) con diseño propio: Aurora, una esfera de partículas animada que refleja lo que hace el asistente; pantalla de bienvenida con sugerencias, telemetría en vivo, actividad, memoria y protocolos. Se adapta a ventanas estrechas.
- **Chat de terminal** (`jarvis chat`), **preguntas directas** (`jarvis ask`, con imágenes o captura de pantalla) y **modo voz sin pantalla** (`jarvis voice`).
- **Proveedores de IA:** Anthropic (Claude), cualquier API compatible con OpenAI (OpenAI, Gemini, Groq, OpenRouter, DeepSeek, LM Studio…) y Ollama nativo. Streaming, llamadas a herramientas y visión en los tres; cambio en caliente.
- **22 herramientas:** comandos de shell, abrir apps/URLs/archivos, búsqueda web y lectura de páginas, clima, capturas con visión, portapapeles, multimedia y volumen, temporizadores, notificaciones, archivos, procesos, energía, calculadora, memoria y protocolos.
- **Cliente MCP** (stdio) para añadir herramientas de cualquier servidor Model Context Protocol.
- **Voz:** pulsar para hablar, manos libres con la palabra "Jarvis", seguimiento sin repetirla; Whisper por API, servidor local o whisper.cpp integrado (`--features local-whisper`); TTS por frases con la voz del sistema, Piper, OpenAI o ElevenLabs.
- **Protocolos** configurables (abrir, shell, decir, esperar, notificar, pedir a la IA).
- **Memoria a largo plazo** e historial de conversación persistente.
- **Permiso** antes de acciones sensibles (también leer claves y abrir archivos locales), con modos confirmar / autónomo / solo lectura.
- Interfaz y personalidad **bilingües** (español / inglés).
- `jarvis doctor` para comprobar claves, micrófono, voces e integraciones.
- Binarios para Linux x86_64, Windows x86_64 y macOS (Apple Silicon e Intel).

[1.0.0]: https://github.com/AstroSoftwareMoon/J.A.R.V.I.S/releases/tag/v1.0.0
