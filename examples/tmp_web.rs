use songlight::web::*;
fn main() {
    let auth = "Authorization: MediaBrowser Token=\"x\"".to_string();
    for (m, u, h) in [("GET", "http://127.0.0.1:8123/README.md", vec![auth.clone()]), ("GET", "http://127.0.0.1:8123/missing", vec![]), ("GET", "http://127.0.0.1:8123/src", vec![auth.clone()]), ("GET", "http://127.0.0.1:8123/src", vec![]), ("GET", "http://127.0.0.1:9/x", vec![]), ("POST", "https://httpbin.org/post", vec![auth])] {
        let mut o = vec![];
        let r = fetch(&Request { method: m, url: u, headers: &h, body: b"", limit: 1_000_000, who: "test", allow_plain: true }, &mut o, &|| false);
        println!("RESULT {m} {u} auth {} -> {r:?} {} bytes", !h.is_empty(), o.len());
    }
}
