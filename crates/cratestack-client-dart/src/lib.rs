mod builders;
mod builders_model;
mod computed_params_view;
mod config;
mod context;
mod dart_types;
mod data_class_view;
mod enum_filter_view;
mod enum_view;
mod fespalier_device_auth;
mod field_view;
mod find_many_order;
mod find_many_views;
mod generator;
mod idents;
mod naming;
mod package_floors;
mod patch_touch;
mod preset_view;
mod release_line;
mod riverpod;
mod streamed_procedure;
mod subscription_specs;
mod templates;
mod templates_fespalier;
mod templates_fragments;
mod views;
mod wire_decode;
mod wire_encode;

pub use config::{
    DEFAULT_FESPALIER_REF, DartGeneratorConfig, DartGeneratorError, DartPreset, GeneratedDartFile,
    GeneratedDartPackage,
};
pub use generator::generate_package;
