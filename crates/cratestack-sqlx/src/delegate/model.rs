//! `ModelDelegate` — the per-model entry point handed out by the
//! generated `Cratestack::<model>()` accessor. Hosts the unbound (no
//! `CratestackContext`) builders for every CRUD/aggregate primitive. Batch
//! and authorize methods live in [`super::model_batch`] and
//! [`super::model_authorize`] respectively.

use cratestack_core::CratestackContext;

use crate::{
    Aggregate, Claim, CreateRecord, CreateWithoutReturning, DeleteMany, DeleteRecord, FindMany,
    FindUnique, InsertIfAbsent, ModelDescriptor, SqlxRuntime, UpdateMany, UpdateRecord,
    UpsertRecord,
};

use super::scoped::ScopedModelDelegate;

#[derive(Debug, Clone, Copy)]
pub struct ModelDelegate<'a, M: 'static, PK: 'static> {
    pub(super) runtime: &'a SqlxRuntime,
    pub(super) descriptor: &'static ModelDescriptor<M, PK>,
}

impl<'a, M: 'static, PK: 'static> ModelDelegate<'a, M, PK> {
    pub fn new(runtime: &'a SqlxRuntime, descriptor: &'static ModelDescriptor<M, PK>) -> Self {
        Self {
            runtime,
            descriptor,
        }
    }

    pub fn descriptor(&self) -> &'static ModelDescriptor<M, PK> {
        self.descriptor
    }

    pub fn bind(self, ctx: CratestackContext) -> ScopedModelDelegate<'a, M, PK> {
        ScopedModelDelegate::new(self, ctx)
    }

    pub fn find_many(&self) -> FindMany<'a, M, PK> {
        FindMany {
            runtime: self.runtime,
            descriptor: self.descriptor,
            filters: Vec::new(),
            order_by: Vec::new(),
            limit: None,
            offset: None,
            lock: Default::default(),
        }
    }

    pub fn find_unique(&self, id: PK) -> FindUnique<'a, M, PK> {
        FindUnique {
            runtime: self.runtime,
            descriptor: self.descriptor,
            id,
            filters: Vec::new(),
            lock: Default::default(),
            policy_kind: crate::query::ReadPolicyKind::Detail,
        }
    }

    pub fn create<I>(&self, input: I) -> CreateRecord<'a, M, PK, I> {
        CreateRecord {
            runtime: self.runtime,
            descriptor: self.descriptor,
            input,
        }
    }

    /// Plain `INSERT` with no `RETURNING` (cratestack#1443), for a role
    /// granted INSERT only. See [`CreateWithoutReturning`].
    pub fn create_without_returning<I>(&self, input: I) -> CreateWithoutReturning<'a, M, PK, I> {
        CreateWithoutReturning {
            runtime: self.runtime,
            descriptor: self.descriptor,
            input,
        }
    }

    /// Lock-free `INSERT ... ON CONFLICT DO NOTHING RETURNING`
    /// (cratestack#1376): needs only INSERT and SELECT privileges, and
    /// works on models with a server-generated id (name a unique
    /// column with `.on_conflict(..)`). See [`InsertIfAbsent`].
    pub fn insert_if_absent<I>(&self, input: I) -> InsertIfAbsent<'a, M, PK, I> {
        InsertIfAbsent {
            runtime: self.runtime,
            descriptor: self.descriptor,
            input,
            conflict_target: cratestack_sql::ConflictTarget::PrimaryKey,
            read_back: true,
        }
    }

    /// Insert-or-update on primary-key conflict. Available only on
    /// models whose `@id` field is client-supplied (no `@default(...)`);
    /// attempting to call this on a model with a server-generated PK
    /// is a compile error.
    pub fn upsert<I>(&self, input: I) -> UpsertRecord<'a, M, PK, I> {
        UpsertRecord {
            runtime: self.runtime,
            descriptor: self.descriptor,
            input,
            conflict_target: cratestack_sql::ConflictTarget::PrimaryKey,
        }
    }

    pub fn update(&self, id: PK) -> UpdateRecord<'a, M, PK> {
        UpdateRecord {
            runtime: self.runtime,
            descriptor: self.descriptor,
            id,
        }
    }

    /// Claim a bounded batch in ONE statement: `UPDATE .. WHERE pk IN
    /// (SELECT .. ORDER BY .. LIMIT .. FOR UPDATE SKIP LOCKED) RETURNING`
    /// (cratestack#1441). Concurrent claimers get disjoint rows and never
    /// wait on each other. See [`Claim`].
    pub fn claim(&self) -> Claim<'a, M, PK> {
        Claim {
            runtime: self.runtime,
            descriptor: self.descriptor,
            filters: Vec::new(),
            order_by: Vec::new(),
            limit: None,
        }
    }

    /// Bulk UPDATE by predicate. Refuses to run without at least one
    /// filter — table-wide bulk updates are a footgun that should be
    /// written in raw SQL.
    pub fn update_many(&self) -> UpdateMany<'a, M, PK> {
        UpdateMany {
            runtime: self.runtime,
            descriptor: self.descriptor,
            filters: Vec::new(),
            bound: Default::default(),
            set_exprs: Vec::new(),
        }
    }

    pub fn delete(&self, id: PK) -> DeleteRecord<'a, M, PK> {
        DeleteRecord {
            runtime: self.runtime,
            descriptor: self.descriptor,
            id,
            if_match: None,
        }
    }

    /// Side-effect-free aggregate read. Returns a builder that
    /// branches into `.count()` / `.sum(col)` / `.avg(col)` /
    /// `.min(col)` / `.max(col)`. Aggregates apply the read policy
    /// AND soft-delete column so the result always describes rows the
    /// caller could retrieve via `find_many`.
    pub fn aggregate(&self) -> Aggregate<'a, M, PK> {
        Aggregate {
            runtime: self.runtime,
            descriptor: self.descriptor,
        }
    }

    /// Bulk DELETE by predicate. Mirrors `update_many`: applies the
    /// delete policy and soft-delete column (if any), fans audit +
    /// outbox out per-row via RETURNING, refuses to run without at
    /// least one filter.
    pub fn delete_many(&self) -> DeleteMany<'a, M, PK> {
        DeleteMany {
            runtime: self.runtime,
            descriptor: self.descriptor,
            filters: Vec::new(),
            bound: Default::default(),
        }
    }
}
