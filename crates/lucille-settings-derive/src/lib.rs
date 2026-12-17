//! Generate typed fields and ordered documentation from plain settings structs.
use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, ExprRange, Fields, Lit, LitStr, Meta, RangeLimits,
    Result, parse_macro_input,
};

#[proc_macro_derive(Settings, attributes(setting))]
pub fn settings(input: TokenStream) -> TokenStream {
    expand_settings(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_derive(SettingChoice, attributes(choice))]
pub fn choice(input: TokenStream) -> TokenStream {
    expand_choice(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn docs(attrs: &[Attribute]) -> String {
    attrs
        .iter()
        .filter_map(|attr| {
            if let Meta::NameValue(meta) = &attr.meta
                && meta.path.is_ident("doc")
                && let Expr::Lit(expr) = &meta.value
                && let Lit::Str(line) = &expr.lit
            {
                Some(line.value().trim().to_owned())
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn expand_settings(input: DeriveInput) -> Result<Tokens> {
    let name = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(Error::new_spanned(name, "Settings requires a struct"));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new_spanned(name, "settings must have named fields"));
    };
    if fields.named.is_empty() || !input.generics.params.is_empty() {
        return Err(Error::new_spanned(
            name,
            "expected a nonempty, non-generic settings struct",
        ));
    }
    let mut defaults = Vec::new();
    let mut constants = Vec::new();
    let mut metadata = Vec::new();
    let mut checks = Vec::new();
    for field in &fields.named {
        let ident = field.ident.as_ref().unwrap();
        let constant = format_ident!("{}", ident.to_string().to_uppercase());
        let ty = &field.ty;
        let vis = &field.vis;
        let description = docs(&field.attrs);
        let mut default = None;
        let mut range = None;
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("setting")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("default") && default.is_none() {
                    default = Some(meta.value()?.parse::<Expr>()?);
                } else if meta.path.is_ident("range") && range.is_none() {
                    let expr = meta.value()?.parse::<ExprRange>()?;
                    match expr {
                        ExprRange {
                            start: Some(start),
                            limits: RangeLimits::Closed(_),
                            end: Some(end),
                            ..
                        } => range = Some((start, end)),
                        _ => return Err(meta.error("expected an inclusive range such as 11..=20")),
                    }
                } else {
                    return Err(meta.error("unknown or repeated setting attribute"));
                }
                Ok(())
            })?;
        }
        let default = default
            .ok_or_else(|| Error::new_spanned(ident, "missing #[setting(default = ...)]"))?;
        defaults.push(quote!(#ident: #default));
        let bounds = if let Some((start, end)) = range {
            checks.push(quote!(Self::#constant.validate_range(self)?;));
            quote!(Some((#start, #end)))
        } else {
            quote!(None)
        };
        constants.push(quote! {
            #vis const #constant: ::lucille_settings::Field<Self, #ty> =
                ::lucille_settings::Field::new(stringify!(#ident), #description, #bounds,
                    |s| &s.#ident, |s| &mut s.#ident);
        });
        metadata.push(quote!(Self::#constant.info()?));
    }
    Ok(quote! {
        impl ::core::default::Default for #name {
            fn default() -> Self { Self { #(#defaults),* } }
        }
        impl #name { #(#constants)* }
        impl ::lucille_settings::Settings for #name {
            fn fields() -> ::core::result::Result<::std::vec::Vec<::lucille_settings::FieldInfo>, ::lucille_settings::Error> {
                Ok(vec![#(#metadata),*])
            }
            fn validate(&self) -> ::core::result::Result<(), ::std::string::String> {
                #(#checks)*
                Ok(())
            }
        }
    })
}

fn expand_choice(input: DeriveInput) -> Result<Tokens> {
    let name = &input.ident;
    let Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(name, "SettingChoice requires an enum"));
    };
    if data.variants.is_empty() || !input.generics.params.is_empty() {
        return Err(Error::new_spanned(
            name,
            "expected a nonempty, non-generic enum",
        ));
    }
    let mut choices = Vec::new();
    for variant in &data.variants {
        let ident = &variant.ident;
        if !matches!(variant.fields, Fields::Unit) {
            return Err(Error::new_spanned(
                ident,
                "setting choices must be unit variants",
            ));
        }
        let description = docs(&variant.attrs);
        let mut label = None;
        for attr in variant.attrs.iter().filter(|a| a.path().is_ident("choice")) {
            attr.parse_nested_meta(|meta| {
                if !meta.path.is_ident("label") || label.is_some() {
                    return Err(meta.error("expected a single label"));
                }
                label = Some(meta.value()?.parse::<LitStr>()?);
                Ok(())
            })?;
        }
        let label = label.unwrap_or_else(|| LitStr::new(&ident.to_string(), ident.span()));
        choices.push(quote! {
            ::lucille_settings::Choice { value:Self::#ident, label:#label, description:#description }
        });
    }
    Ok(quote! {
        impl ::lucille_settings::SettingChoice for #name {
            const CHOICES: &'static [::lucille_settings::Choice<Self>] = &[#(#choices),*];
        }
    })
}
