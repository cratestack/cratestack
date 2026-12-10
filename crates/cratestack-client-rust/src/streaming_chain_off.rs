//! Without the `cose` feature there is no signed stream: `ChainStream` is
//! uninhabited, so the pump's chain branch compiles away.

pub(crate) enum ChainStream {}

impl ChainStream {
    pub(crate) async fn pump<S, T, E, F>(
        self,
        _chunks: S,
        _tx: tokio::sync::mpsc::Sender<Result<T, E>>,
        _convert_error: F,
    ) {
        match self {}
    }
}
