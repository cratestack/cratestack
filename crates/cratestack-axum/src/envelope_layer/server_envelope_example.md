```
use std::sync::atomic::{AtomicUsize, Ordering};

use bytes::Bytes;
use cratestack_axum::envelope_layer::{
    OpenedRequest, SealContext, Sealed, ServerEnvelope, async_trait,
};
use cratestack_core::{Binding, CratestackError};
use cratestack_cose::CoseEnvelope;

/// The COSE envelope, counting the requests it opens.
struct Counted {
    inner: CoseEnvelope,
    opened: AtomicUsize,
}

#[async_trait]
impl ServerEnvelope for Counted {
    fn media_type(&self) -> &'static str {
        ServerEnvelope::media_type(&self.inner)
    }

    fn is_envelope_content_type(&self, content_type: &str) -> bool {
        ServerEnvelope::is_envelope_content_type(&self.inner, content_type)
    }

    async fn open_request(
        &self,
        body: Bytes,
        bind: &Binding<'_>,
    ) -> Result<OpenedRequest, CratestackError> {
        self.opened.fetch_add(1, Ordering::Relaxed);
        ServerEnvelope::open_request(&self.inner, body, bind).await
    }

    async fn seal_response(
        &self,
        payload: &[u8],
        bind: &Binding<'_>,
        context: &SealContext,
    ) -> Result<Sealed, CratestackError> {
        ServerEnvelope::seal_response(&self.inner, payload, bind, context).await
    }
}
```

The method-call form reaches the inherent method instead, and fails:

```compile_fail,E0308
# use bytes::Bytes;
# use cratestack_axum::envelope_layer::OpenedRequest;
# use cratestack_core::{Binding, CratestackError};
# use cratestack_cose::CoseEnvelope;
async fn open(
    inner: &CoseEnvelope,
    body: Bytes,
    bind: &Binding<'_>,
) -> Result<OpenedRequest, CratestackError> {
    inner.open_request(body, bind).await
}
```
