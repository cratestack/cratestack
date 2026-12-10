//! `Cratestack` and `BoundCratestack` method accessors. Each model
//! contributes one method on each that hands out a `ModelDelegate` /
//! `ScopedModelDelegate` for that model.

use cratestack_core::Model;
use quote::quote;

use crate::shared::composite_key::primary_key_type;
use crate::shared::{ident, to_snake_case};

pub(crate) fn generate_model_accessor(model: &Model) -> proc_macro2::TokenStream {
    let method_ident = ident(&to_snake_case(&model.name));
    let model_ident = ident(&model.name);
    let descriptor_ident = ident(&format!(
        "{}_MODEL",
        to_snake_case(&model.name).to_uppercase()
    ));
    let primary_key_type = primary_key_type(model, &quote! { models });

    quote! {
        pub fn #method_ident(&self) -> ::cratestack::ModelDelegate<'_, models::#model_ident, #primary_key_type> {
            ::cratestack::ModelDelegate::new(&self.runtime, &models::#descriptor_ident)
        }
    }
}

/// `IsolatedCratestack`'s accessor for one model: the same `ModelDelegate`
/// `Cratestack` hands out, built over the handle's transaction-bound
/// runtime (docs/design/procedure-isolation.md §3).
pub(crate) fn generate_isolated_model_accessor(model: &Model) -> proc_macro2::TokenStream {
    let method_ident = ident(&to_snake_case(&model.name));
    let model_ident = ident(&model.name);
    let primary_key_type = primary_key_type(model, &quote! { models });

    quote! {
        pub fn #method_ident(&self) -> ::cratestack::ModelDelegate<'_, models::#model_ident, #primary_key_type> {
            self.inner.#method_ident()
        }
    }
}

pub(crate) fn generate_bound_model_accessor(model: &Model) -> proc_macro2::TokenStream {
    let method_ident = ident(&to_snake_case(&model.name));
    let model_ident = ident(&model.name);
    let primary_key_type = primary_key_type(model, &quote! { models });

    quote! {
        pub fn #method_ident(&self) -> ::cratestack::ScopedModelDelegate<'_, models::#model_ident, #primary_key_type> {
            self.inner.#method_ident().bind(self.ctx.clone())
        }
    }
}
