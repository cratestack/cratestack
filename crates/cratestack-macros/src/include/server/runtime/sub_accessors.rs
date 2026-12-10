//! The two sub-accessor surfaces hanging off a `db = Postgres`
//! `Cratestack` — `views()` and `queries()` — and the modules they return
//! into.
//!
//! Split out of [`super::postgres`] (which keeps the `Cratestack`/
//! `BoundCratestack`/`CratestackBuilder` trio itself) per the workspace's
//! 200-line file ceiling. They belong together: both are read-only
//! sub-namespaces reached through one accessor method, both are
//! server-internal with no wire counterpart, and both are emitted from a
//! per-declaration token list the composer collects.
//!
//! One structural difference, and it is deliberate. `Views` holds the
//! runtime (a `ViewDelegate` is built from it directly), while `Queries`
//! holds the whole `Cratestack` — a query's generated `run` takes the
//! handle so it can reach `pool()` without the generated code needing
//! access to `SqlxRuntime`'s internals. See
//! `crate::query::accessor`'s doc comment for why the query accessor is a
//! forwarder to that `run` rather than a second entry point of its own.

use quote::quote;

/// `pub mod views { ... }` — always emitted, empty or not, because
/// `Cratestack::views()` is unconditional.
pub(super) fn views_module(
    view_accessors: &[proc_macro2::TokenStream],
) -> proc_macro2::TokenStream {
    quote! {
        pub mod views {
            //! View sub-accessor (ADR-0003). `runtime.views()` returns
            //! a `Views<'_>` whose methods hand out `ViewDelegate`s for
            //! each `view` block declared in the schema.
            pub struct Views<'a> {
                pub(super) runtime: &'a ::cratestack::__private::SqlxRuntime,
            }

            impl<'a> Views<'a> {
                pub(super) fn new(runtime: &'a ::cratestack::__private::SqlxRuntime) -> Self {
                    Self { runtime }
                }

                #(#view_accessors)*
            }
        }
    }
}

/// `pub fn queries(&self) -> queries::Queries<'_>` — emitted **only** when
/// the schema declares at least one `query` block (cratestack#867).
///
/// The `pub mod queries` it returns into is emitted under the same
/// condition (see `include/server.rs`), so an unconditional accessor would
/// name a module that isn't there. That module is also where the
/// `Queries` struct itself lives, rather than here beside `Views`: its
/// methods reference sibling query modules by bare path, and keeping them
/// in one module is what makes `loyalty_fee_summary::Args` resolve without
/// a `super::` prefix that would have to change if the nesting moved.
pub(super) fn queries_accessor(
    query_accessors: &[proc_macro2::TokenStream],
) -> proc_macro2::TokenStream {
    if query_accessors.is_empty() {
        return proc_macro2::TokenStream::new();
    }
    quote! {
        /// Declarative custom-SQL reads (`query` blocks). Each method
        /// forwards to that query's generated `run`, which checks its
        /// `@allow`/`@deny` policy before executing anything.
        ///
        /// That policy gates *whether the call is permitted*, not which
        /// rows the SQL matches — a `query` body gets none of the
        /// soft-delete or row-level filtering a generated read does. See
        /// `docs/design/declarative-custom-query.md` §6.
        pub fn queries(&self) -> queries::Queries<'_> {
            queries::Queries::new(self)
        }
    }
}

/// The `db = Postgres` handle's registry of live subscriptions
/// (cratestack#1381): the accessor and the builder's replacement.
pub(super) fn postgres_stream_revocations() -> proc_macro2::TokenStream {
    quote! {
        impl Cratestack {
            /// The registry live subscriptions are watched in: call
            /// `revoke` on it to end a principal's streams, and
            /// `publish` / `follow` to carry that to every replica.
            pub fn stream_revocations(&self) -> &::cratestack::StreamRevocations {
                self.runtime.stream_revocations()
            }
        }

        impl CratestackBuilder {
            /// Replace the registry live subscriptions are watched in, to
            /// bound its tombstones or name the keys streams are held
            /// under. The default never revokes anything.
            pub fn with_stream_revocations(
                mut self,
                revocations: ::cratestack::StreamRevocations,
            ) -> Self {
                self.runtime = self.runtime.with_stream_revocations(revocations);
                self
            }
        }
    }
}

/// `transaction_with` / `transaction_with_retry` on the handle (cratestack#1444),
/// delegating to the field `rt` (`runtime` on `Cratestack`, `inner` on the
/// `@isolation` handle).
pub(in crate::include::server) fn transaction_option_methods(
    rt: proc_macro2::Ident,
) -> proc_macro2::TokenStream {
    quote! {
        /// [`Self::transaction`] with per-transaction options: isolation,
        /// read-only, `lock_timeout`, `statement_timeout`, an expected
        /// level (cratestack#1444). See `::cratestack::TxOptions`.
        pub async fn transaction_with<F, T>(
            &self,
            options: ::cratestack::TxOptions,
            body: F,
        ) -> Result<T, ::cratestack::CratestackError>
        where
            F: AsyncFnOnce(&mut ::cratestack::Tx) -> Result<T, ::cratestack::CratestackError>,
        {
            self.#rt.transaction_with(options, body).await
        }

        /// [`Self::transaction_with`], re-run from scratch on the
        /// `RetryPolicy`'s SQLSTATEs, a bounded number of times. `body`
        /// runs once per attempt: keep non-transactional effects (object
        /// store, HTTP) out of it. See `::cratestack::RetryPolicy`.
        pub async fn transaction_with_retry<F, T>(
            &self,
            options: ::cratestack::TxOptions,
            policy: ::cratestack::RetryPolicy,
            body: F,
        ) -> Result<T, ::cratestack::CratestackError>
        where
            F: AsyncFn(&mut ::cratestack::Tx) -> Result<T, ::cratestack::CratestackError>,
        {
            self.#rt.transaction_with_retry(options, policy, body).await
        }
    }
}
