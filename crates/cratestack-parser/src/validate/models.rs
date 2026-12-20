use std::collections::BTreeMap;
use std::collections::BTreeSet;

use cratestack_core::{Schema, TypeArity};

use crate::diagnostics::{SchemaError, span_error};
use crate::validate::builder_setter_collisions::{
    validate_no_add_setter_collision, validate_no_build_setter_collision,
};
use crate::validate::collect::record;
use crate::validate::column_generation::validate_db_enforce;
use crate::validate::computed_attribute::{
    ComputedFieldSupport, validate_computed_field_attribute,
};
use crate::validate::default_functions::validate_default;
use crate::validate::field_attributes::{FieldHost, validate_field_attributes};
use crate::validate::fields::{
    validate_field_policy_attributes, validate_field_reserved_identifier,
};
use crate::validate::key_relation_attributes::validate_key_and_relation_attributes;
use crate::validate::list_columns::validate_field_list_arity_support;
use crate::validate::model_attributes::{validate_model_attributes, validate_model_version_field};
use crate::validate::model_relation::validate_field_relation;
use crate::validate::patch_touch_flag_collisions::validate_no_touch_flag_collision;
use crate::validate::reserved_idents::validate_reserved_identifier;
use crate::validate::route_collisions::validate_model_route_collisions;
use crate::validate::server_only_placement as server_only;
use crate::validate::snake_case_collisions::{
    validate_field_column_collisions, validate_model_name_collisions,
};
use crate::validate::type_names::{
    collect_type_decl_names, reject_type_decl_as_model_field_type, validate_type_ref,
};
use crate::validate::validators::validate_validator_attributes;

/// Every model is validated independently, so one broken model does not hide
/// the next. Within a single model the first problem still wins — a model whose
/// field type is unknown is not a useful place to keep looking.
pub(super) fn validate_models_collecting(
    schema: &Schema,
    type_names: &BTreeSet<String>,
    page_item_type_names: &BTreeSet<String>,
    find_many_model_names: &BTreeSet<String>,
    errors: &mut Vec<SchemaError>,
) {
    let model_names = schema
        .models
        .iter()
        .map(|model| model.name.as_str())
        .collect::<BTreeSet<_>>();

    // See `type_names::reject_type_decl_as_model_field_type` (#230): a
    // `type` block cannot back a model field's storage column.
    let type_decl_names = collect_type_decl_names(schema);

    record(errors, || validate_model_name_collisions(&schema.models));
    record(errors, || validate_model_route_collisions(&schema.models));
    record(errors, || {
        super::storage_map_collisions::validate_table_name_collisions(schema)
    });

    for model in &schema.models {
        record(errors, || {
            validate_reserved_identifier(
                &model.name,
                model.name_span,
                &format!("model `{}`", model.name),
            )?;
            validate_field_column_collisions(&model.fields, "model", &model.name)?;
            super::storage_map_collisions::validate_stored_column_collisions(model, &model_names)?;
            super::storage_map_collisions::validate_soft_delete_column(model)?;
            validate_no_build_setter_collision(
                model
                    .fields
                    .iter()
                    .map(|field| (field.name.as_str(), field.span)),
                "model",
                &model.name,
            )?;
            validate_no_add_setter_collision(
                model.fields.iter().map(|field| {
                    (
                        field.name.as_str(),
                        field.span,
                        matches!(field.ty.arity, TypeArity::List),
                    )
                }),
                "model",
                &model.name,
            )?;
            validate_no_touch_flag_collision(
                model.fields.iter().map(|field| {
                    let is_nullable_patch_field = matches!(field.ty.arity, TypeArity::Optional)
                        && !model_names.contains(field.ty.name.as_str())
                        && !field.is_primary_key();
                    (field.name.as_str(), field.span, is_nullable_patch_field)
                }),
                &model.name,
            )?;

            let mut fields = BTreeMap::new();
            let mut has_primary_key = false;
            // cratestack#536: two field-level `@id` attributes on one model is
            // a multi-column primary key by another spelling. `@@id([a, b])`
            // is hard-rejected at macro expansion citing #136
            // (`reject_composite_primary_keys` in
            // `cratestack-macros/src/include/parse.rs`) because codegen (query
            // builders, routing, generated clients) still assumes exactly one
            // scalar `@id` — but nothing stopped this equivalent form from
            // reaching `cratestack-migrate`, which marks every `@id`-tagged
            // column `primary_key = true` and happily emits a real
            // multi-column `PRIMARY KEY`. Track the first `@id` field so a
            // second one is rejected with the same #136 reasoning, keeping
            // both spellings consistent.
            let mut first_id_field: Option<&str> = None;
            for field in &model.fields {
                if fields.insert(field.name.clone(), field.span).is_some() {
                    return Err(span_error(
                        format!("duplicate field `{}` on model `{}`", field.name, model.name),
                        field.span,
                    ));
                }
                if field.is_primary_key() {
                    if let Some(first) = first_id_field {
                        return Err(span_error(
                            format!(
                                "model `{}` declares more than one field-level `@id` (`{}` and `{}`), \
                             which is a multi-column primary key — the same restriction as \
                             `@@id([...])`, not yet supported by codegen (query builders, routing, \
                             and generated clients still assume a single scalar `@id`); see \
                             https://github.com/cratestack/cratestack/issues/136 for status. Use \
                             exactly one `@id` field.",
                                model.name, first, field.name,
                            ),
                            field.span,
                        ));
                    }
                    first_id_field = Some(field.name.as_str());
                    has_primary_key = true;
                }
                validate_computed_field_attribute(
                    field,
                    "model",
                    &model.name,
                    ComputedFieldSupport::Supported,
                )?;
                validate_field_reserved_identifier(field, "model", &model.name)?;
                validate_type_ref(
                    type_names,
                    page_item_type_names,
                    find_many_model_names,
                    &schema.declared_extensions,
                    &field.ty,
                    field.span,
                    crate::validate::type_names::TypeRefAllow {
                        vector: true,
                        spatial: true,
                        int_width: true,
                        ..Default::default()
                    },
                )?;
                reject_type_decl_as_model_field_type(&type_decl_names, &model.name, field)?;
                super::validators::items::reject_items_on_relation(
                    &model.name,
                    field,
                    &model_names,
                )?;
                validate_validator_attributes(&model.name, field)?;
                super::share_attributes::validate_no_share_field(&model.name, field)?;
                validate_field_policy_attributes(&model.name, field)?;
                server_only::validate_model_field(schema, model, field, &model_names)?;
                validate_default(schema, &model.name, field)?;
                validate_field_attributes(FieldHost::Model, &model.name, field)?;
                super::storage_map::validate_map_not_on_relation(&model.name, field, &model_names)?;
                validate_db_enforce(&model.name, field, &model_names)?;
                validate_key_and_relation_attributes("model", &model.name, field)?;
                super::int_width::validate_int_width(schema, &model.name, field)?;
                validate_field_list_arity_support(schema, &model.name, &model_names, field)?;
                validate_field_relation(schema, model, field, &model_names)?;
            }

            validate_model_attributes(model, &model_names)?;

            if !has_primary_key {
                has_primary_key = model.attributes.iter().any(|a| a.raw.starts_with("@@id("));
            }

            if !has_primary_key {
                return Err(span_error(
                    format!(
                        "model `{}` is missing an @id field (or a model-level @@id([...]) composite key)",
                        model.name
                    ),
                    model.span,
                ));
            }

            validate_model_version_field(model)?;
            Ok(())
        });
    }
}
