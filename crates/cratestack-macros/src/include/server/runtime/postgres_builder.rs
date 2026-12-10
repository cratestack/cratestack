//! The `impl CratestackBuilder` block of the `db = Postgres` runtime
//! ([`super::postgres::build_runtime_block`]), split out to keep that file
//! under the line ceiling. Emitted tokens are unchanged.

use quote::quote;

pub(super) fn builder_impl() -> proc_macro2::TokenStream {
    quote! {
        impl CratestackBuilder {
            /// Install a custom [`::cratestack::AuditSink`] (cratestack#473) —
            /// every `@@audit` mutation run through the built `Cratestack`
            /// fans out to it, in addition to the always-on
            /// `cratestack_audit` table row. See
            /// `::cratestack::__private::SqlxRuntime::with_audit_sink`'s doc
            /// comment for the in-transaction-vs-post-commit dispatch
            /// contract.
            pub fn with_audit_sink(
                mut self,
                sink: ::std::sync::Arc<dyn ::cratestack::AuditSink>,
            ) -> Self {
                self.runtime = self.runtime.with_audit_sink(sink);
                self
            }

            /// Retries an `@isolation` procedure gets after a serialization
            /// failure or deadlock before the call fails with `409
            /// TRANSACTION_ABORTED` (default 3; `0` disables retry). See
            /// docs/design/procedure-isolation.md §5.
            pub fn with_isolation_max_retries(mut self, max_retries: u32) -> Self {
                self.runtime = self.runtime.with_isolation_max_retries(max_retries);
                self
            }

            pub fn build(self) -> Cratestack {
                Cratestack {
                    runtime: self.runtime,
                }
            }
        }
    }
}
