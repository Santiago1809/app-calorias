include!("src/cloud/env.rs");

fn main() {
    // S43(a): optional cloud configuration. Never print its values.
    println!("cargo:rerun-if-changed=cloud.env");
    let parsed = CloudEnv::load_file(std::path::Path::new("cloud.env"));
    let (url, key, client_id) = match parsed {
        Some(env) => (env.url, env.publishable_key, env.google_client_id),
        None => (String::new(), String::new(), String::new()),
    };
    println!("cargo:rustc-env=SOMA_CLOUD_URL={url}");
    println!("cargo:rustc-env=SOMA_CLOUD_PUBLISHABLE_KEY={key}");
    println!("cargo:rustc-env=SOMA_GOOGLE_WEB_CLIENT_ID={client_id}");
    tauri_build::build()
}
