//! Writes the Swift file, the header and the module map from the built
//! library, as the page of `UniFFI` has it.

fn main() {
    uniffi::uniffi_bindgen_swift();
}
