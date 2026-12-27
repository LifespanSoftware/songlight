use songlight::{dj, web};
fn main() {
    for (m, u, h, b) in [
        ("POST", "https://accounts.spotify.com/api/token", "Content-Type: application/x-www-form-urlencoded", "grant_type=authorization_code&code=x&redirect_uri=http%3A%2F%2F127.0.0.1%3A8000%2Fcallback&client_id=00000000000000000000000000000000&code_verifier=x"),
        ("POST", "https://api.spotify.com/v1/me/playlists", "Authorization: Bearer nothing", "{\"name\":\"x\"}"),
        ("POST", "https://httpbin.org/post", "X-Test: hello", "caf\u{e9} body"),
        ("GET", "https://api.github.com/repos/LifespanSoftware/songlight/releases/latest", "", ""),
    ] {
        let hs: Vec<String> = if h.is_empty() { vec![] } else { vec![h.into()] };
        let mut out = vec![];
        let r = web::fetch(&web::Request { method: m, url: u, headers: &hs, body: b.as_bytes(), limit: 5_000_000, who: "test", allow_plain: false }, &mut out, &|| false);
        println!("{m} {u}: {r:?} {}", String::from_utf8_lossy(&out).chars().take(500).collect::<String>());
    }
    let m = std::sync::Arc::new(std::sync::Mutex::new(dj::mix::Mixer::default()));
    println!("speakers: {:?}", dj::out::open(&m).map(|s| s.lost()));
}
