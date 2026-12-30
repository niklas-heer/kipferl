#[path = "../../.cargo/release-link.rs"]
mod release_link;

fn main() {
    release_link::configure_release_binary_linking();
}
