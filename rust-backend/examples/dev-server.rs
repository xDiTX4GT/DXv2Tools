use dxv2tools_backend_rust::app;

/// Server HTTP biasa untuk development lokal.
/// Jalankan dengan: `cargo run --example dev-server`
#[tokio::main]
async fn main() {
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".to_string());
    let addr = format!("0.0.0.0:{port}");

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap();

    println!("Server running on http://{addr}/rust-api");

    axum::serve(listener, app())
        .await
        .unwrap();
}
