use std::collections::BTreeSet;

use cratestack_core::ModelVerb;
use cratestack_core::route_naming;
use cratestack_core::{Model, Procedure, TypeArity, computed_params_type_name};

use crate::dart_types::dart_type;
use crate::idents::{dart_identifier, pluralize, to_camel_case};
use crate::naming::{
    is_paged_model, is_relation_field, primary_key_field, procedure_wrapper_name,
    scalar_model_fields,
};
use crate::views::{
    ComputedParamsFieldView, ConstantView, ModelAccessorView, ModelApiView, ProcedureView,
    SelectedFieldAccessorView, SelectedRelationAccessorView, SelectionGroupView,
    SelectionModelView,
};
use crate::wire_decode::decode_value_expr;
use crate::wire_encode::encode_value_expr;

pub(crate) fn build_selection_group(
    model: &Model,
    model_names: &BTreeSet<&str>,
) -> SelectionGroupView {
    let field_group_name = format!("{}FieldNames", model.name);
    let include_group_name = format!("{}IncludeNames", model.name);
    let fields = scalar_model_fields(model, model_names)
        .into_iter()
        .map(|field| ConstantView {
            const_name: dart_identifier(&to_camel_case(&field.name)),
            value: field.name.clone(),
        })
        .collect();
    let includes = model
        .fields
        .iter()
        .filter(|field| is_relation_field(model_names, field))
        .map(|field| ConstantView {
            const_name: dart_identifier(&to_camel_case(&field.name)),
            value: field.name.clone(),
        })
        .collect();

    SelectionGroupView {
        field_group_name,
        fields,
        include_group_name,
        includes,
    }
}

pub(crate) fn build_selection_model(
    model: &Model,
    models: &[Model],
    model_names: &BTreeSet<&str>,
    enum_names: &BTreeSet<&str>,
) -> SelectionModelView {
    let scalar_fields = scalar_model_fields(model, model_names)
        .into_iter()
        .map(|field| SelectedFieldAccessorView {
            identifier: dart_identifier(&field.name),
            wire_name: field.name.clone(),
            dart_type: dart_type(&field.ty, true),
            decode_expr: decode_value_expr(
                &format!("_value['{}']", field.name),
                &field.ty,
                enum_names,
                true,
                &format!("Projected{}", model.name),
                &field.name,
            ),
        })
        .collect();
    let relations = model
        .fields
        .iter()
        .filter(|field| is_relation_field(model_names, field))
        .map(|field| {
            let target_model = models
                .iter()
                .find(|candidate| candidate.name == field.ty.name)
                .expect("validated relation should target known model");
            SelectedRelationAccessorView {
                identifier: dart_identifier(&field.name),
                wire_name: field.name.clone(),
                target_selection_class_name: format!("{}Selection", target_model.name),
                target_include_selection_class_name: format!(
                    "{}IncludeSelection",
                    target_model.name
                ),
                target_projected_class_name: format!("Projected{}", target_model.name),
                is_list: field.ty.arity == TypeArity::List,
            }
        })
        .collect();

    SelectionModelView {
        model_name: model.name.clone(),
        selection_class_name: format!("{}Selection", model.name),
        include_selection_class_name: format!("{}IncludeSelection", model.name),
        projected_class_name: format!("Projected{}", model.name),
        scalar_fields,
        relations,
    }
}

pub(crate) fn build_model_accessor(model: &Model, provider_prefix: &str) -> ModelAccessorView {
    ModelAccessorView {
        accessor: pluralize(&to_camel_case(&model.name)),
        api_class_name: format!("{}Api", model.name),
        provider_name: format!("{provider_prefix}{}ApiProvider", model.name),
    }
}

pub(crate) fn build_model_api(model: &Model) -> ModelApiView {
    let primary_key = primary_key_field(model).expect("validated schemas always have an id field");
    let paged = is_paged_model(model);
    // cratestack#743: one shared source of truth, consulted once here
    // for every verb this view gates.
    let verbs = cratestack_core::model_verbs(model);
    // The typed client computedParams surface — see
    // `docs/design/computed-fields.md`'s "Downstream" section: the typed
    // `{Model}ComputedParams` class replaces the v1 untyped
    // `Map<String, Object?>?` escape hatch. `computed_params_class_name`
    // and `computed_params_fields` are always in lockstep with each
    // other and with `has_parameterized_computed_fields` below — all
    // three are one computation, kept as separate fields because every
    // template call site branches on the bool.
    let computed_params_fields: Vec<ComputedParamsFieldView> = model
        .fields
        .iter()
        .filter_map(|field| {
            computed_params_type_name(field).map(|params_type| {
                let identifier = dart_identifier(&field.name);
                let builder_setter = if identifier == "build" {
                    "setBuild".to_owned()
                } else {
                    identifier.clone()
                };
                ComputedParamsFieldView {
                    identifier,
                    wire_name: field.name.clone(),
                    params_type: params_type.to_owned(),
                    builder_setter,
                }
            })
        })
        .collect();
    let computed_params_class_name = if computed_params_fields.is_empty() {
        None
    } else {
        Some(format!("{}ComputedParams", model.name))
    };
    ModelApiView {
        api_class_name: format!("{}Api", model.name),
        model_name: model.name.clone(),
        op_ids: cratestack_core::ModelOpIds::rpc(&model.name),
        create_input_name: format!("Create{}Input", model.name),
        update_input_name: format!("Update{}Input", model.name),
        // cratestack#345: must match the server's real Axum route
        // registration exactly (`cratestack-macros::axum::model::routes`)
        // — derived through the shared canonical algorithm, not this
        // crate's own `to_snake_case`/`pluralize` (client-only identifier
        // naming, not a wire-format contract).
        route: format!("/{}", route_naming::model_route_segment(&model.name)),
        detail_route: format!("/{}/$id", route_naming::model_route_segment(&model.name)),
        primary_key_type: dart_type(&primary_key.ty, false),
        primary_key_wire_expr: encode_value_expr("id", &primary_key.ty, &BTreeSet::new(), false),
        is_paged: paged,
        list_return_type: if paged {
            format!("Page<{}>", model.name)
        } else {
            format!("List<{}>", model.name)
        },
        list_decode_expr: if paged {
            format!(
                "Page<{}>.fromWire(cratestackAsValueMap(body), decodeItem: (item) => {}.fromWire(cratestackAsValueMap(item)))",
                model.name, model.name
            )
        } else {
            format!(
                "cratestackAsValueList(body).map((item) => {}.fromWire(cratestackAsValueMap(item))).toList(growable: false)",
                model.name
            )
        },
        has_parameterized_computed_fields: !computed_params_fields.is_empty(),
        computed_params_class_name,
        computed_params_fields,
        allows_list: verbs.contains(&ModelVerb::List),
        allows_get: verbs.contains(&ModelVerb::Get),
        allows_create: verbs.contains(&ModelVerb::Create),
        allows_update: verbs.contains(&ModelVerb::Update),
        allows_delete: verbs.contains(&ModelVerb::Delete),
        allows_subscribe: verbs.contains(&ModelVerb::Subscribe),
        subscribe_op_id: ModelVerb::Subscribe.rpc_op_id(&model.name),
        subscribe_route: cratestack_core::model_subscribe_route(&model.name).replace('$', "\\$"),
    }
}

pub(crate) fn build_procedure(
    procedure: &Procedure,
    occupied_type_names: &BTreeSet<String>,
    enum_names: &BTreeSet<&str>,
) -> ProcedureView {
    let streamed = crate::streamed_procedure::streamed_item(procedure, enum_names);
    ProcedureView {
        name: procedure.name.clone(),
        op_id: cratestack_core::procedure_op_key(procedure, true),
        method_name: to_camel_case(&procedure.name),
        args_name: procedure_wrapper_name(procedure, occupied_type_names),
        return_type: dart_type(&procedure.return_type, false),
        // The server's own derivation, `@api_version` prefix included, then
        // `$` escaped for the single-quoted Dart literal it lands in.
        route: cratestack_core::procedure_route::procedure_rest_route_path(procedure)
            .replace('$', "\\$"),
        return_decode_expr: decode_value_expr(
            "body",
            &procedure.return_type,
            enum_names,
            false,
            "Procedure",
            &procedure.name,
        ),
        kind: match procedure.kind {
            cratestack_core::ProcedureKind::Query => "query",
            cratestack_core::ProcedureKind::Mutation => "mutation",
        },
        frames: procedure.frames().map(cratestack_core::FramesMode::as_str),
        streamed_item_type: streamed.clone().map(|(item_type, _)| item_type),
        streamed_item_decode_expr: streamed.map(|(_, decode)| decode),
    }
}
