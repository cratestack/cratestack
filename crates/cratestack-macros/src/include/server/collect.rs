//! Per-element token collection for the server composer. Walks the
//! parsed schema once and materializes every generator output the
//! final `quote!` needs into named fields on [`ServerCollected`].
//! Returning a struct (rather than inlining ~30 `.iter().map(...)`
//! chains into the orchestrator's `quote!{...}`) keeps the
//! orchestrator under the 200-LoC budget without changing emission
//! order.

mod models;
mod procedures;

use cratestack_core::Schema;
use proc_macro::TokenStream;
use syn::LitStr;

use crate::client::generate_client_module_with;
use crate::computed::{
    computed_bearing_names, generate_compose_helpers, generate_model_computed_field_descriptors,
    generate_model_computed_field_resolver_methods, generate_type_computed_field_descriptors,
    generate_type_computed_field_resolver_methods, generate_wire_structs,
};
use crate::event::generate_event_module;
use crate::shared::schema_lit;
use crate::transport::{
    generate_model_op_descriptors, generate_model_rpc_dispatch_arms,
    generate_model_subscribe_op_descriptor, generate_procedure_op_descriptor,
    generate_procedure_rpc_dispatch_arm, generate_subscription_module,
    generate_subscription_procedure_op_descriptor, generate_topics_module,
};
use crate::types::{generate_enum_type, generate_type_struct};
use crate::validators::{Validating, generate_type_validate_impl};

pub(super) type Ts = proc_macro2::TokenStream;

pub(super) struct ServerCollected {
    pub(super) transport_style_str: String,
    pub(super) is_rpc: bool,
    /// `transport rpc cbor_only` (cratestack#1380).
    pub(super) cbor_only: bool,
    pub(super) mixin_names: Vec<syn::LitStr>,
    pub(super) model_names: Vec<syn::LitStr>,
    pub(super) type_names: Vec<syn::LitStr>,
    pub(super) enum_names: Vec<syn::LitStr>,
    pub(super) procedure_names: Vec<syn::LitStr>,
    pub(super) view_names: Vec<syn::LitStr>,
    pub(super) type_structs: Vec<Ts>,
    pub(super) enum_types: Vec<Ts>,
    pub(super) computed_field_descriptors: Vec<Ts>,
    pub(super) computed_field_resolver_methods: Vec<Ts>,
    pub(super) compose_helpers: Vec<Ts>,
    pub(super) wire_structs: Vec<Ts>,
    pub(super) model_structs: Vec<Ts>,
    pub(super) pg_from_row_impls: Vec<Ts>,
    pub(super) primary_key_accessor_impls: Vec<Ts>,
    pub(super) model_descriptors: Vec<Ts>,
    pub(super) field_modules: Vec<Ts>,
    pub(super) create_input_structs: Vec<Ts>,
    pub(super) update_input_structs: Vec<Ts>,
    pub(super) upsert_input_impls: Vec<Ts>,
    pub(super) find_many_input_structs: Vec<Ts>,
    pub(super) model_accessors: Vec<Ts>,
    pub(super) bound_model_accessors: Vec<Ts>,
    pub(super) view_structs: Vec<Ts>,
    pub(super) view_descriptors: Vec<Ts>,
    pub(super) view_pg_from_row_impls: Vec<Ts>,
    pub(super) view_accessors: Vec<Ts>,
    /// `query` emission (cratestack#867). Note what is *not* here: no
    /// `query_op_descriptors`, no `query_rpc_dispatch_arms`, no
    /// `query_axum_routes`, no entry in `generated_client_module`. A
    /// `query` is server-internal by design (design §5), and the way that
    /// is guaranteed is that the route/op/client loops below never see one
    /// — not a filter they could forget to apply.
    pub(super) query_modules: Vec<Ts>,
    pub(super) query_from_row_impls: Vec<Ts>,
    pub(super) query_accessors: Vec<Ts>,
    pub(super) procedure_modules: Vec<Ts>,
    pub(super) procedure_registry_methods: Vec<Ts>,
    pub(super) procedure_axum_handler_defs: Vec<Ts>,
    pub(super) procedure_axum_routes: Vec<Ts>,
    pub(super) procedure_transport_constants: Vec<Ts>,
    pub(super) model_axum_handler_defs: Vec<Ts>,
    pub(super) model_axum_routes: Vec<Ts>,
    pub(super) model_transport_constants: Vec<Ts>,
    pub(super) op_descriptor_entries: Vec<Ts>,
    pub(super) route_transport_entries: Vec<Ts>,
    pub(super) rpc_dispatch_arms: Vec<Ts>,
    /// Every subscription op id, as string literals, for `/rpc/subscribe`.
    pub(super) rpc_subscription_ops: Vec<Ts>,
    /// The expression, over an RPC handler's `state`, that builds the
    /// schema's `SubscriptionDispatch`.
    pub(super) subscription_dispatcher: Ts,
    pub(super) generated_client_module: Ts,
    pub(super) generated_event_module: Ts,
    pub(super) generated_subscription_module: Ts,
}

pub(super) fn collect_server_schema(
    schema: &Schema,
    schema_path: &LitStr,
    db: super::super::parse::ServerDb,
) -> Result<ServerCollected, TokenStream> {
    let postgres = db == super::super::parse::ServerDb::Postgres;
    let model_name_set = schema
        .models
        .iter()
        .map(|model| model.name.as_str())
        .collect();
    let enum_name_set = crate::shared::enum_name_set(&schema.enums);
    let auth = schema.auth.as_ref();
    let auth_required_default = schema.auth.is_some();
    // `transport` is `Rest` or `Rpc` — mutually exclusive, so this single
    // boolean is enough to pick between the RPC op-registry surface and
    // the REST route-descriptor surface below; exactly one of
    // `ROUTE_TRANSPORTS`/`OPS` ends up non-empty for a given schema. (Up
    // through 0.8.4 there was a third `TransportStyle::Grpc` variant, and a
    // third `is_grpc` boolean gated here so `Grpc` fell into neither the
    // RPC nor the REST branch — gRPC's own service methods were the active
    // binding in that case, built separately and spliced in by
    // `compose_server_schema`. gRPC support was removed in 0.8.5; with only
    // two `TransportStyle` variants left, `is_rpc` alone is exhaustive —
    // reintroducing a third transport without a matching third branch here
    // would silently fall through into the REST branch instead of failing
    // to compile, so treat that as the hazard to guard against if this
    // ever grows a variant again.)
    let is_rpc = matches!(schema.transport, cratestack_core::TransportStyle::Rpc);

    let mixin_names = schema.mixins.iter().map(|m| schema_lit(&m.name)).collect();
    let model_names = schema.models.iter().map(|m| schema_lit(&m.name)).collect();
    let type_names = schema.types.iter().map(|t| schema_lit(&t.name)).collect();
    let enum_names = schema.enums.iter().map(|e| schema_lit(&e.name)).collect();
    let procedure_names = schema
        .procedures
        .iter()
        .map(|p| schema_lit(&p.name))
        .collect();
    let view_names = schema.views.iter().map(|v| schema_lit(&v.name)).collect();
    // The server composer alone adds `ValidateFields` to a `type` or a
    // `model`: only it has procedures and `?computedParams=` to run them on
    // (the embedded composer has none, the client composer never validates
    // what it sends). Computed once here and handed to every generator that
    // needs it, not rebuilt by each.
    let validating = Validating::of(&schema.types, &schema.models);
    let type_structs = schema
        .types
        .iter()
        .flat_map(|ty| {
            [
                generate_type_struct(ty, &enum_name_set),
                generate_type_validate_impl(ty, &validating),
            ]
        })
        .collect();
    let enum_types = schema.enums.iter().map(generate_enum_type).collect();
    // `@computed` fields exist on both `type` and `model` declarations
    // (docs/design/computed-fields.md) — collect descriptors/resolver
    // methods from both.
    let computed_field_descriptors = schema
        .types
        .iter()
        .flat_map(|ty| generate_type_computed_field_descriptors(ty).into_iter())
        .chain(
            schema
                .models
                .iter()
                .flat_map(|model| generate_model_computed_field_descriptors(model).into_iter()),
        )
        .collect();
    let computed_field_resolver_methods =
        schema
            .types
            .iter()
            .flat_map(|ty| generate_type_computed_field_resolver_methods(ty).into_iter())
            .chain(schema.models.iter().flat_map(|model| {
                generate_model_computed_field_resolver_methods(model).into_iter()
            }))
            .collect();

    // Which owners a procedure output needs composed before encoding
    // (docs/design/computed-fields.md's "Procedure outputs" section) —
    // computed once and threaded into both the compose-fn emission below
    // and `procedures::collect_procedures`, which needs it per-procedure
    // to decide whether a given dispatch fn's tail composes at all.
    let bearing = computed_bearing_names(schema);
    let compose_helpers = generate_compose_helpers(schema, &model_name_set, &bearing);
    let wire_structs = generate_wire_structs(schema, &model_name_set, &enum_name_set, &bearing);

    let mc = models::collect_models(
        schema,
        schema_path,
        &model_name_set,
        &enum_name_set,
        auth,
        &validating,
    )?;
    let pc = procedures::collect_procedures(
        schema,
        schema_path,
        &enum_name_set,
        auth,
        &bearing,
        &validating,
    )?;

    // RPC op descriptors + dispatch arms — see docs/design/rpc-transport.md.
    // Both `OPS` and `ROUTE_TRANSPORTS` consts are always emitted (for uniform
    // introspection), but the schema's `transport` directive picks which slice
    // is non-empty.
    let (op_descriptor_entries, route_transport_entries) = if is_rpc {
        let mut ops = Vec::new();
        for procedure in &schema.procedures {
            ops.push(generate_procedure_op_descriptor(
                procedure,
                auth_required_default,
            ));
        }
        for model in schema.models.iter().filter(|m| !models::is_composite(m)) {
            ops.extend(generate_model_op_descriptors(model, auth_required_default));
            if let Some(subscribe_op) =
                generate_model_subscribe_op_descriptor(model, auth_required_default)
            {
                ops.push(subscribe_op);
            }
        }
        for procedure in &schema.subscription_procedures {
            ops.push(generate_subscription_procedure_op_descriptor(
                procedure,
                auth_required_default,
            ));
        }
        (ops, Vec::new())
    } else {
        let mut routes = Vec::new();
        routes.extend(pc.transport_entries.iter().cloned());
        routes.extend(mc.transport_entries.iter().cloned());
        (Vec::new(), routes)
    };

    let rpc_dispatch_arms: Vec<Ts> = if is_rpc {
        let mut arms = Vec::new();
        for procedure in &schema.procedures {
            arms.push(generate_procedure_rpc_dispatch_arm(procedure));
        }
        for model in schema.models.iter().filter(|m| !models::is_composite(m)) {
            arms.extend(generate_model_rpc_dispatch_arms(model));
        }
        arms
    } else {
        Vec::new()
    };

    // `/rpc/subscribe/{op_id}` (§3.4a): every subscription op, model feeds
    // (`db = Postgres`) and `subscription procedure`s (slice S4).
    let rpc_subscription_ops: Vec<Ts> = if is_rpc {
        let feeds = schema
            .models
            .iter()
            .filter(|_| postgres)
            .filter(|model| {
                cratestack_core::model_verbs(model).contains(&cratestack_core::ModelVerb::Subscribe)
            })
            .map(|model| cratestack_core::ModelVerb::Subscribe.rpc_op_id(&model.name));
        let procedures = schema
            .subscription_procedures
            .iter()
            .map(|procedure| cratestack_core::subscription_procedure_op_key(procedure, true));
        feeds
            .chain(procedures)
            .map(|op| quote::quote! { #op })
            .collect()
    } else {
        Vec::new()
    };
    let subscription_dispatcher = if schema.subscription_procedures.is_empty() {
        quote::quote! { state.db.subscriptions() }
    } else {
        quote::quote! { state.db.subscriptions(state.registry.clone()) }
    };

    // Composite-`@@id` models have no wire surface yet, so no client methods.
    let wire_models: Vec<cratestack_core::Model> = schema
        .models
        .iter()
        .filter(|m| !models::is_composite(m))
        .cloned()
        .collect();
    let generated_client_module = generate_client_module_with(
        &wire_models,
        &schema.procedures,
        &schema.subscription_procedures,
        schema.transport,
        &bearing,
        schema.cbor_only,
    )
    .map_err(|e| compile_error(schema_path, e))?;
    let generated_event_module =
        generate_event_module(&schema.models).map_err(|e| compile_error(schema_path, e))?;
    // The transport-neutral subscription dispatcher (slice S5a) the SSE
    // arms above open through; empty for a schema with no `@@subscribe`.
    let mut generated_subscription_module =
        generate_subscription_module(&crate::transport::SubscriptionSchema {
            models: &wire_models,
            model_names: &model_name_set,
            enum_names: &enum_name_set,
            procedures: &schema.subscription_procedures,
            webtransport: schema
                .declared_extensions
                .contains(&cratestack_core::ExtensionKind::Webtransport),
            websocket: schema
                .declared_extensions
                .contains(&cratestack_core::ExtensionKind::Websocket),
            rpc: is_rpc,
            postgres,
        })
        .map_err(|e| compile_error(schema_path, e))?;
    // Topics (slice S4) ride in the same token stream: `pub mod topics`.
    generated_subscription_module.extend(generate_topics_module(
        &schema.topics,
        &schema.types,
        &enum_name_set,
        postgres,
    ));

    // View emission — see ADR-0003. Views participate in the server
    // composer only when they declare `@@server_sql` (or `@@sql` as a
    // shorthand). Views with only `@@embedded_sql` are skipped here
    // because their SQL body wouldn't compile against Postgres.
    let mut view_structs = Vec::new();
    let mut view_descriptors = Vec::new();
    let mut view_pg_from_row_impls = Vec::new();
    let mut view_accessors = Vec::new();
    for view in &schema.views {
        if view.server_sql().is_none() {
            continue;
        }
        view_structs.push(crate::view::generate_view_struct_only(view, &enum_name_set));
        let descriptor = crate::view::generate_view_descriptor(
            view,
            &schema.models,
            &schema.types,
            &schema.enums,
            auth,
        )
        .map_err(|e| compile_error(schema_path, e))?;
        view_descriptors.push(descriptor);
        view_pg_from_row_impls.push(crate::view::generate_view_pg_from_row_impl(
            view,
            &enum_name_set,
        ));
        view_accessors.push(crate::view::generate_view_accessor(view));
    }

    // `query` emission (cratestack#867). Collected after views because
    // it reads the same `types`/`enums` name sets, and — like views —
    // contributes to none of the transport/client collections above.
    let mut query_modules = Vec::new();
    let mut query_accessors = Vec::new();
    for query in &schema.queries {
        query_modules.push(
            crate::query::generate_query_module(query, &schema.types, &enum_name_set, auth)
                .map_err(|e| compile_error(schema_path, e))?,
        );
        query_accessors.push(crate::query::generate_query_accessor(query));
    }
    let query_from_row_impls = crate::query::generate_query_result_from_row_impls(
        &schema.queries,
        &schema.types,
        &enum_name_set,
    );

    Ok(ServerCollected {
        transport_style_str: schema.transport.as_str().to_owned(),
        is_rpc,
        cbor_only: schema.cbor_only,
        mixin_names,
        model_names,
        type_names,
        enum_names,
        procedure_names,
        view_names,
        type_structs,
        enum_types,
        computed_field_descriptors,
        computed_field_resolver_methods,
        compose_helpers,
        wire_structs,
        model_structs: mc.structs,
        pg_from_row_impls: mc.pg_from_row_impls,
        primary_key_accessor_impls: mc.primary_key_accessor_impls,
        model_descriptors: mc.descriptors,
        field_modules: mc.field_modules,
        create_input_structs: mc.create_input_structs,
        update_input_structs: mc.update_input_structs,
        upsert_input_impls: mc.upsert_input_impls,
        find_many_input_structs: mc.find_many_input_structs,
        model_accessors: mc.accessors,
        bound_model_accessors: mc.bound_accessors,
        view_structs,
        view_descriptors,
        view_pg_from_row_impls,
        view_accessors,
        query_modules,
        query_from_row_impls,
        query_accessors,
        procedure_modules: pc.modules,
        procedure_registry_methods: pc.registry_methods,
        procedure_axum_handler_defs: pc.axum_handler_defs,
        procedure_axum_routes: pc.axum_routes,
        procedure_transport_constants: pc.transport_constants,
        model_axum_handler_defs: mc.axum_handler_defs,
        model_axum_routes: mc.axum_routes,
        model_transport_constants: mc.transport_constants,
        op_descriptor_entries,
        route_transport_entries,
        rpc_dispatch_arms,
        rpc_subscription_ops,
        subscription_dispatcher,
        generated_client_module,
        generated_event_module,
        generated_subscription_module,
    })
}

pub(super) fn compile_error(schema_path: &LitStr, error: String) -> TokenStream {
    syn::Error::new(schema_path.span(), error)
        .to_compile_error()
        .into()
}
