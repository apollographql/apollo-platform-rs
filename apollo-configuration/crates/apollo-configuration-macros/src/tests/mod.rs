mod enums;
mod serde_name;
mod structs;
mod tuples;

fn pretty_print(tokens: proc_macro2::TokenStream) -> String {
    let file = syn::parse2(tokens).expect("valid tokens");
    prettyplease::unparse(&file)
}
