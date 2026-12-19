# soma-stt

Lógica pura del dictado local de sôma: validación y preparación de PCM (16 kHz,
recorte de silencio, normalización), posprocesado del texto (marcadores,
repeticiones, límite de tamaño), vocabulario de comidas y detección de eco de
pista.

No contiene motor de inferencia: el dictado en Android lo hace el plugin Kotlin
`SttPlugin` con sherpa-onnx (Moonshine/Whisper/transducer ONNX), y los modelos se
descargan desde la app (no van dentro del APK).
