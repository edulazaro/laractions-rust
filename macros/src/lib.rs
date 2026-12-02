//! The `#[action]` attribute of the `laractions` crate.
//!
//! Depend on `laractions`, which re-exports the attribute. See its documentation.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{
    Expr, ExprLit, FnArg, GenericArgument, ImplItem, ImplItemFn, ItemImpl, Lit, Meta, Pat, PathArguments, ReturnType,
    Token, Type,
};

/// Turn the `handle` method of an impl into an action.
///
/// ```ignore
/// #[derive(Default, Serialize, Deserialize)]
/// pub struct SendEmail {}
///
/// #[action(tries = 5, queue = "emails")]
/// impl SendEmail {
///     async fn handle(&self, email: String, subject: String, mailer: Inject<Mailer>) -> laravel::Result<()> {
///         mailer.send(&email, &subject).await
///     }
/// }
/// ```
///
/// Options: `name = ".."` (the stable name the queue stores), `tries = 5`, `delay = 30`,
/// `queue = ".."`, `rules(field = "required|string", ..)` and `model = Type`, which may be
/// repeated and binds a model passed to `on` into the `Option<Type>` field named after the type.
#[proc_macro_attribute]
pub fn action(args: TokenStream, input: TokenStream) -> TokenStream {
    match expand(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

#[derive(Default)]
struct Options {
    name: Option<syn::LitStr>,
    tries: Option<syn::LitInt>,
    delay: Option<syn::LitInt>,
    queue: Option<syn::LitStr>,
    rules: Vec<(String, String)>,
    models: Vec<Type>,
}

fn parse_options(args: TokenStream2) -> syn::Result<Options> {
    let mut options = Options::default();

    for meta in Punctuated::<Meta, Token![,]>::parse_terminated.parse2(args)? {
        match meta {
            Meta::NameValue(item) => {
                let key = item.path.get_ident().map(ToString::to_string).unwrap_or_default();

                match key.as_str() {
                    "name" => options.name = Some(string(&item.value, "name")?),
                    "queue" => options.queue = Some(string(&item.value, "queue")?),
                    "tries" => options.tries = Some(integer(&item.value, "tries")?),
                    "delay" => options.delay = Some(integer(&item.value, "delay")?),
                    "model" => match &item.value {
                        Expr::Path(path) => options.models.push(Type::Path(syn::TypePath {
                            qself: None,
                            path: path.path.clone(),
                        })),
                        other => {
                            return Err(syn::Error::new_spanned(
                                other,
                                "`model` is a type, such as `model = User`",
                            ));
                        }
                    },
                    _ => {
                        return Err(syn::Error::new_spanned(
                            &item.path,
                            "unknown option: expected `name`, `tries`, `delay`, `queue`, `rules` or `model`",
                        ));
                    }
                }
            }
            Meta::List(list) if list.path.is_ident("rules") => {
                let rules = Punctuated::<syn::MetaNameValue, Token![,]>::parse_terminated.parse2(list.tokens)?;

                for rule in rules {
                    let field = rule
                        .path
                        .get_ident()
                        .map(ToString::to_string)
                        .ok_or_else(|| syn::Error::new_spanned(&rule.path, "a rule is named after a parameter"))?;

                    options.rules.push((field, string(&rule.value, "a rule")?.value()));
                }
            }
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "expected an option such as `tries = 5` or `rules(email = \"required|email\")`",
                ));
            }
        }
    }

    Ok(options)
}

fn string(value: &Expr, what: &str) -> syn::Result<syn::LitStr> {
    match value {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text), ..
        }) => Ok(text.clone()),
        other => Err(syn::Error::new_spanned(other, format!("`{what}` is a string literal"))),
    }
}

fn integer(value: &Expr, what: &str) -> syn::Result<syn::LitInt> {
    match value {
        Expr::Lit(ExprLit {
            lit: Lit::Int(number), ..
        }) => Ok(number.clone()),
        other => Err(syn::Error::new_spanned(other, format!("`{what}` is a whole number"))),
    }
}

fn last_segment(ty: &Type) -> Option<&syn::PathSegment> {
    match ty {
        Type::Path(path) => path.path.segments.last(),
        Type::Reference(reference) => last_segment(&reference.elem),
        _ => None,
    }
}

fn first_argument(segment: &syn::PathSegment) -> Option<&Type> {
    match &segment.arguments {
        PathArguments::AngleBracketed(arguments) => arguments.args.iter().find_map(|argument| match argument {
            GenericArgument::Type(ty) => Some(ty),
            _ => None,
        }),
        _ => None,
    }
}

/// Whether a parameter of this type receives a whole array: the "attribute bag".
fn is_bag(ty: &Type) -> bool {
    let Some(segment) = last_segment(ty) else {
        return false;
    };

    if segment.ident == "Option" {
        return first_argument(segment).is_some_and(is_bag);
    }

    matches!(
        segment.ident.to_string().as_str(),
        "Value" | "Map" | "HashMap" | "BTreeMap" | "IndexMap" | "Vec" | "VecDeque" | "HashSet" | "BTreeSet"
    )
}

fn is_optional(ty: &Type) -> bool {
    last_segment(ty).is_some_and(|segment| segment.ident == "Option")
}

fn snake(name: &str) -> String {
    let mut snake = String::new();

    for (index, character) in name.chars().enumerate() {
        if character.is_uppercase() {
            if index > 0 {
                snake.push('_');
            }

            snake.extend(character.to_lowercase());
        } else {
            snake.push(character);
        }
    }

    snake
}

fn expand(args: TokenStream2, input: TokenStream2) -> syn::Result<TokenStream2> {
    let options = parse_options(args)?;
    let implementation: ItemImpl = syn::parse2(input)?;

    if implementation.trait_.is_some() || !implementation.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &implementation.self_ty,
            "`#[action]` goes on an inherent impl without generics, as in `#[action] impl SendEmail { .. }`",
        ));
    }

    let ty = &implementation.self_ty;
    let handle: &ImplItemFn = implementation
        .items
        .iter()
        .find_map(|item| match item {
            ImplItem::Fn(function) if function.sig.ident == "handle" => Some(function),
            _ => None,
        })
        .ok_or_else(|| syn::Error::new_spanned(ty, "an action requires an async `handle` method"))?;

    if handle.sig.asyncness.is_none() {
        return Err(syn::Error::new_spanned(&handle.sig, "`handle` must be `async`"));
    }

    match handle.sig.inputs.first() {
        Some(FnArg::Receiver(receiver)) if receiver.reference.is_some() && receiver.mutability.is_none() => {}
        _ => {
            return Err(syn::Error::new_spanned(
                &handle.sig,
                "`handle` takes `&self`, then the action's arguments",
            ));
        }
    }

    let mut parameters = Vec::new();
    let mut statements = Vec::new();
    let mut call = Vec::new();

    for (index, argument) in handle.sig.inputs.iter().skip(1).enumerate() {
        let FnArg::Typed(argument) = argument else {
            continue;
        };
        let Pat::Ident(name) = &*argument.pat else {
            return Err(syn::Error::new_spanned(
                &argument.pat,
                "an argument of `handle` is a plain name, as in `email: String`",
            ));
        };
        let binding = format_ident!("__action_argument_{index}");
        let ty = &*argument.ty;

        if last_segment(ty).is_some_and(|segment| segment.ident == "Inject") {
            let service = last_segment(ty)
                .and_then(first_argument)
                .ok_or_else(|| syn::Error::new_spanned(ty, "`Inject` names the service: `Inject<Mailer>`"))?;

            statements.push(quote! {
                let #binding: #ty = ::laravel::container::resolve::<#service>().await?;
            });
        } else {
            let label = name.ident.to_string();
            let label = label.trim_start_matches("r#");
            let optional = is_optional(ty);
            let bag = is_bag(ty);

            parameters.push(quote! {
                ::laractions::Parameter { name: #label, optional: #optional, bag: #bag }
            });
            statements.push(quote! {
                let #binding: #ty = __arguments.take::<#ty>(<Self as ::laractions::Action>::NAME, #label)?;
            });
        }

        call.push(binding);
    }

    let (output, wrap) = output(&handle.sig.output);
    let name = options.name.as_ref().map_or_else(
        || quote!(::std::concat!(::std::module_path!(), "::", ::std::stringify!(#ty))),
        |name| quote!(#name),
    );
    let tries = options.tries.as_ref().map(|tries| {
        quote! { fn tries() -> u32 { #tries } }
    });
    let delay = options.delay.as_ref().map(|delay| {
        quote! { fn delay() -> ::std::option::Option<u64> { ::std::option::Option::Some(#delay) } }
    });
    let queue = options.queue.as_ref().map(|queue| {
        quote! { fn queue() -> ::std::option::Option<&'static str> { ::std::option::Option::Some(#queue) } }
    });
    let rules = options.rules.iter().map(|(field, rule)| quote!((#field, #rule)));
    let binds = options.models.iter().map(|model| {
        let field = format_ident!(
            "{}",
            snake(
                &last_segment(model)
                    .map(|segment| segment.ident.to_string())
                    .unwrap_or_default()
            )
        );

        quote! {
            if let ::std::option::Option::Some(model) = __model.downcast_ref::<#model>() {
                self.#field = ::std::option::Option::Some(::std::clone::Clone::clone(model));

                return true;
            }
        }
    });
    let rebinds = options.models.iter().map(|model| {
        let field = format_ident!(
            "{}",
            snake(
                &last_segment(model)
                    .map(|segment| segment.ident.to_string())
                    .unwrap_or_default()
            )
        );

        quote! {
            if __morph == <#model as ::laravel::model::Model>::META.morph {
                self.#field = ::std::option::Option::Some(::laractions::__private::find::<#model>(__key).await?);

                return ::std::result::Result::Ok(true);
            }
        }
    });

    Ok(quote! {
        #implementation

        impl ::laractions::Action for #ty {
            type Output = #output;

            const NAME: &'static str = #name;

            #tries
            #delay
            #queue

            fn rules() -> &'static [(&'static str, &'static str)] {
                &[#(#rules),*]
            }

            fn parameters() -> &'static [::laractions::Parameter] {
                &[#(#parameters),*]
            }

            fn invoke<'a>(
                &'a self,
                mut __arguments: ::laractions::Resolved,
            ) -> impl ::std::future::Future<Output = ::laravel::Result<Self::Output>> + ::std::marker::Send + 'a {
                async move {
                    #(#statements)*

                    let __output = self.handle(#(#call),*).await;

                    #wrap
                }
            }

            fn bind(&mut self, __model: &(dyn ::std::any::Any + ::std::marker::Send + ::std::marker::Sync)) -> bool {
                #(#binds)*

                false
            }

            fn rebind<'a>(
                &'a mut self,
                __morph: &'a str,
                __key: &'a ::laractions::__private::Value,
            ) -> impl ::std::future::Future<Output = ::laravel::Result<bool>> + ::std::marker::Send + 'a {
                async move {
                    #(#rebinds)*

                    ::std::result::Result::Ok(false)
                }
            }
        }

        ::laractions::__private::inventory::submit! {
            ::laractions::__private::Registration::new::<#ty>()
        }
    })
}

/// The type an action returns, and the code that turns what `handle` returned into a `Result`.
fn output(output: &ReturnType) -> (TokenStream2, TokenStream2) {
    let ReturnType::Type(_, ty) = output else {
        return (quote!(()), quote!(::std::result::Result::Ok(__output)));
    };

    match last_segment(ty) {
        Some(segment) if segment.ident == "Result" => {
            let ok = first_argument(segment).map_or_else(|| quote!(()), |ok| quote!(#ok));

            (ok, quote!(__output.map_err(::std::convert::Into::into)))
        }
        _ => (quote!(#ty), quote!(::std::result::Result::Ok(__output))),
    }
}
