//! `db = Postgres` runtime block: `Cratestack` (the sqlx-backed delegate
//! hub), `BoundCratestack` (context-bound view), `CratestackBuilder`, plus
//! `schema_summary()`. Byte-identical to the pre-cratestack#328 output —
//! this file is the exact original `build_runtime_block` body, just moved
//! under `runtime/` alongside its `db = None` sibling
//! ([`super::none::build_runtime_block`]).

use quote::quote;

use super::sub_accessors;

pub(super) fn build_runtime_block(
    model_accessors: &[proc_macro2::TokenStream],
    bound_model_accessors: &[proc_macro2::TokenStream],
    view_accessors: &[proc_macro2::TokenStream],
    query_accessors: &[proc_macro2::TokenStream],
) -> proc_macro2::TokenStream {
    let views_module = sub_accessors::views_module(view_accessors);
    let queries_accessor = sub_accessors::queries_accessor(query_accessors);
    let revocations = sub_accessors::postgres_stream_revocations();
    let tx_options = sub_accessors::transaction_option_methods(quote::format_ident!("runtime"));

    quote! {
        #[derive(Clone)]
        pub struct Cratestack {
            runtime: ::cratestack::__private::SqlxRuntime,
        }

        #[derive(Clone)]
        pub struct BoundCratestack<'a> {
            inner: &'a Cratestack,
            ctx: ::cratestack::CratestackContext,
        }

        pub struct CratestackBuilder {
            runtime: ::cratestack::__private::SqlxRuntime,
        }

        impl Cratestack {
            pub fn builder(pool: ::cratestack::sqlx::PgPool) -> CratestackBuilder {
                CratestackBuilder {
                    runtime: ::cratestack::__private::SqlxRuntime::new(pool),
                }
            }

            pub fn bind_context(&self, ctx: ::cratestack::CratestackContext) -> BoundCratestack<'_> {
                BoundCratestack { inner: self, ctx }
            }

            pub fn pool(&self) -> &::cratestack::sqlx::PgPool {
                self.runtime.pool()
            }

            /// Compose several writes in one Postgres transaction without
            /// naming a `sqlx` type (cratestack#513): `body` receives an
            /// opaque `::cratestack::Tx` it can pass straight to any write
            /// builder's `run_in_tx` (e.g.
            /// `self.some_model().create(..).run_in_tx(tx, &ctx)`); commits
            /// on `Ok`, rolls back on `Err`. See
            /// `::cratestack::__private::SqlxRuntime::transaction`'s doc
            /// comment for the full rollback-timing and no-retry rationale.
            ///
            /// **Composing `run_in_tx` calls through here does not, by
            /// itself, fan out to an installed `AuditSink` or deliver
            /// `@@emit` events (cratestack#534)** — that stays exactly as
            /// caller-driven as it is when you open the transaction
            /// yourself via `self.pool().begin()`. Collect each
            /// `RunInTxOutcome::audit_events` and call
            /// [`Cratestack::dispatch_audit_sink`] once this returns `Ok`,
            /// and call `self.events().drain()` for the outbox half. See
            /// `::cratestack::__private::SqlxRuntime::transaction`'s doc
            /// comment for why this can't be made automatic here.
            pub async fn transaction<F, T>(
                &self,
                body: F,
            ) -> Result<T, ::cratestack::CratestackError>
            where
                F: AsyncFnOnce(&mut ::cratestack::Tx) -> Result<T, ::cratestack::CratestackError>,
            {
                self.runtime.transaction(body).await
            }

            #tx_options

            /// The database's `clock_timestamp()` (cratestack#1418), one
            /// clock shared by every replica, unlike `@default(now())`,
            /// which is this process's clock. Inside `db.transaction(..)`
            /// call `tx.now()` (or `tx.transaction_now()`) instead.
            pub async fn now(&self) -> Result<::cratestack::DateTime, ::cratestack::CratestackError> {
                self.runtime.now().await
            }

            /// Fan out `AuditEvent`s a caller-managed `run_in_tx`
            /// transaction built and persisted, but could not dispatch
            /// itself (cratestack#534): `run_in_tx` returns a
            /// `RunInTxOutcome` carrying the events instead of dispatching
            /// them, because it has no reliable "after commit" point of
            /// its own — the caller owns `tx` and decides if/when it
            /// commits. Call this once, after your own `tx.commit()`
            /// succeeds, passing the concatenated `audit_events` from
            /// every `RunInTxOutcome` produced inside that transaction.
            /// Errors are logged, not returned — same best-effort contract
            /// as the dispatch `.run(..)` already performs automatically;
            /// see `::cratestack::__private::dispatch_audit_sink`'s doc
            /// comment for the full reasoning.
            ///
            /// Calling this is the caller's responsibility, not something
            /// `run_in_tx` or this combinator does for you — see
            /// cratestack#534's PR body for why option (a) (this) was
            /// chosen over a runtime-owned commit hook (option (b)) or
            /// leaving the gap undocumented (option (c)).
            ///
            /// The `@@emit` event outbox has the identical after-commit
            /// gap, but does **not** need an equivalent new method here:
            /// `enqueue_event_outbox` already writes its row inside `tx`
            /// (same in-transaction guarantee this crate gives the audit
            /// table), and draining re-scans `cratestack_event_outbox` for
            /// anything undelivered rather than needing a specific event
            /// handed back — so the pre-existing `Cratestack::events().drain()`
            /// (cratestack#390) already closes that half; call it the same
            /// way, after your own commit succeeds.
            pub async fn dispatch_audit_sink(&self, events: &[::cratestack::AuditEvent]) {
                ::cratestack::__private::dispatch_audit_sink(&self.runtime, events).await
            }

            pub fn bind_auth<P: ::cratestack::serde::Serialize>(
                &self,
                principal: Option<P>,
            ) -> Result<BoundCratestack<'_>, ::cratestack::CratestackError> {
                let ctx = ::cratestack::CratestackContext::from_principal(principal)?;
                Ok(self.bind_context(ctx))
            }

            #(#model_accessors)*

            pub fn events(&self) -> events::Subscriptions<'_> {
                events::Subscriptions::new(&self.runtime)
            }

            pub fn views(&self) -> views::Views<'_> {
                views::Views::new(&self.runtime)
            }

            #queries_accessor
        }

        impl<'a> BoundCratestack<'a> {
            pub fn context(&self) -> &::cratestack::CratestackContext {
                &self.ctx
            }

            /// See [`Cratestack::dispatch_audit_sink`] — identical
            /// contract, just forwarded through the bound handle so
            /// `.bind(ctx)` callers don't need to hold onto the unbound
            /// `Cratestack` separately.
            pub async fn dispatch_audit_sink(&self, events: &[::cratestack::AuditEvent]) {
                self.inner.dispatch_audit_sink(events).await
            }

            #(#bound_model_accessors)*
        }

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

        pub fn schema_summary() -> ::cratestack::SchemaSummary {
            ::cratestack::SchemaSummary {
                mixins: MIXINS,
                models: MODELS,
                types: TYPES,
                enums: ENUMS,
                procedures: PROCEDURES,
                views: VIEWS,
            }
        }

        #revocations

        #views_module
    }
}
