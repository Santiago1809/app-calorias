use thiserror::Error;

/// Errores tipados del dictado local, con mensajes en español listos para mostrar.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SttError {
    #[error("El audio está vacío.")]
    EmptyAudio,
    #[error("El audio no es válido: debe ser PCM de 16 bits (número par de bytes).")]
    OddByteLength,
    #[error("El audio es demasiado corto: dicta al menos 0,3 segundos.")]
    TooShort,
    #[error("El audio es demasiado largo: el máximo es 30 segundos.")]
    TooLong,
    #[error("La frecuencia de muestreo no es compatible: debe estar entre 8000 y 48000 Hz.")]
    UnsupportedSampleRate,
    #[error("No se escuchó nada.")]
    Silence,
    #[error("No pude cargar el modelo de dictado: {0}")]
    Model(String),
    #[error("No pude transcribir el audio: {0}")]
    Inference(String),
    #[error("Se canceló el dictado.")]
    Cancelled,
}
