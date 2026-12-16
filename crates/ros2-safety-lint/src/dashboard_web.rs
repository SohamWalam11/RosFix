//! `rosfix dashboard --web`: open the hosted dashboard page with the user's own data.
//!
//! The page is a static file on GitHub Pages. The data travels in the URL *fragment*
//! (`#v1=<base64url(zlib(JSON))>`), which browsers never send to the server: the hosted page
//! decodes it in the browser, so nothing is uploaded and the site never sees anyone's workspace.
//! The fragment does stay in the browser's own history, like any URL the user opens.

use std::io::Write;

/// Where the hosted page lives (the `/report/` route of the project website; `/dashboard/` there
/// shows project-wide results). `ROSFIX_DASHBOARD_URL` overrides it (self-hosting, testing).
pub const DEFAULT_URL: &str = "https://sohamwalam11.github.io/RosFix/report/";

/// Browsers accept URLs of several megabytes, but a fragment this large is already slow to
/// open; beyond it the caller should fall back to the local file.
pub const MAX_FRAGMENT: usize = 1_500_000;

const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Unpadded base64url.
pub fn base64url(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = chunk.len();
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let v = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..=n {
            out.push(B64URL[((v >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// The fragment payload for `json`: `v1=` + base64url of its zlib compression.
pub fn fragment(json: &str) -> String {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(json.as_bytes()).expect("in-memory write");
    let bytes = z.finish().expect("in-memory zlib");
    format!("v1={}", base64url(&bytes))
}

/// The URL that opens the hosted page with `json` as its data, or an error when the data is
/// too large for a URL.
pub fn url(json: &str) -> Result<String, String> {
    let base = std::env::var("ROSFIX_DASHBOARD_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
    if !(base.starts_with("https://")
        || base.starts_with("http://localhost")
        || base.starts_with("http://127.0.0.1"))
    {
        return Err(format!(
            "ROSFIX_DASHBOARD_URL must be https (or localhost): {base}"
        ));
    }
    let frag = fragment(json);
    if frag.len() > MAX_FRAGMENT {
        return Err(format!(
            "the dashboard data is too large for a URL ({} KB compressed); use the local page \
             (`rosfix dashboard` without --web)",
            frag.len() / 1024
        ));
    }
    let base = base.split('#').next().unwrap_or(&base);
    Ok(format!("{base}#{frag}"))
}

/// Removes what a URL should not carry: the workspace's absolute path, which can contain the
/// user name, becomes its folder name. URLs get copied and shared; the local page keeps the path.
pub fn redact(payload: &mut serde_json::Value) {
    if let Some(w) = payload.get_mut("scan").and_then(|s| s.get_mut("workspace"))
        && let Some(path) = w.as_str()
    {
        let name = path
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_string();
        *w = serde_json::Value::String(name);
    }
    // Source code stays on the machine: no snippets and no fix diffs in a URL.
    if let Some(list) = payload
        .get_mut("scan")
        .and_then(|s| s.get_mut("findings"))
        .and_then(|f| f.as_array_mut())
    {
        for f in list {
            if let Some(o) = f.as_object_mut() {
                o.remove("code");
            }
            if let Some(o) = f.get_mut("fix").and_then(|x| x.as_object_mut()) {
                o.remove("diff");
            }
        }
    }
}

/// Opens `target` (a URL or a file path) in the default browser.
pub fn open(target: &str) -> Result<(), String> {
    let status = if cfg!(target_os = "windows") {
        // `start` treats the first quoted argument as a window title.
        std::process::Command::new("cmd")
            .args(["/C", "start", "", target])
            .status()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(target).status()
    } else {
        std::process::Command::new("xdg-open").arg(target).status()
    };
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!(
            "could not open a browser ({s}); open it yourself:\n{target}"
        )),
        Err(e) => Err(format!(
            "could not open a browser ({e}); open it yourself:\n{target}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn decode_b64url(s: &str) -> Vec<u8> {
        let val = |c: u8| B64URL.iter().position(|&x| x == c).unwrap() as u32;
        let mut out = Vec::new();
        for chunk in s.as_bytes().chunks(4) {
            let mut v = 0u32;
            for (i, &c) in chunk.iter().enumerate() {
                v |= val(c) << (18 - 6 * i);
            }
            let bytes = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
            out.extend_from_slice(&bytes[..chunk.len() - 1]);
        }
        out
    }

    #[test]
    fn redact_keeps_source_code_out_of_the_url() {
        let mut v = serde_json::json!({"scan": {
            "workspace": "/home/someone/ws",
            "findings": [{
                "rule": "P003",
                "code": {"first": 1, "lines": ["secret: 1"]},
                "fix": {"description": "rename", "diff": [{"removed": ["a"], "added": ["b"]}]},
            }],
        }});
        redact(&mut v);
        let f = &v["scan"]["findings"][0];
        assert_eq!(v["scan"]["workspace"], "ws");
        assert!(f.get("code").is_none());
        assert!(f["fix"].get("diff").is_none());
        assert_eq!(f["fix"]["description"], "rename");
    }

    #[test]
    fn base64url_matches_known_vectors() {
        // RFC 4648 test vectors, unpadded, URL alphabet.
        for (input, want) in [
            ("", ""),
            ("f", "Zg"),
            ("fo", "Zm8"),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg"),
            ("fooba", "Zm9vYmE"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64url(input.as_bytes()), want);
        }
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
    }

    #[test]
    fn fragment_round_trips_like_the_page_decodes_it() {
        let json = r#"{"scan":{"errors":1,"rules":{"P003":2}},"note":"ünïcode / slashes"}"#;
        let f = fragment(json);
        let b64 = f.strip_prefix("v1=").unwrap();
        assert!(b64.bytes().all(|b| B64URL.contains(&b)), "URL-safe");
        let mut out = String::new();
        flate2::read::ZlibDecoder::new(&decode_b64url(b64)[..])
            .read_to_string(&mut out)
            .unwrap();
        assert_eq!(out, json);
    }

    #[test]
    fn redact_keeps_only_the_workspace_folder_name() {
        for (path, want) in [
            (r"C:\Users\alice\ws\robot_ws", "robot_ws"),
            ("/home/alice/robot_ws/", "robot_ws"),
            ("robot_ws", "robot_ws"),
        ] {
            let mut v = serde_json::json!({"v": 1, "scan": {"workspace": path, "errors": 2}});
            redact(&mut v);
            assert_eq!(v["scan"]["workspace"], want);
            assert_eq!(v["scan"]["errors"], 2);
            assert!(!v.to_string().contains("alice"));
        }
    }

    #[test]
    fn url_keeps_data_in_the_fragment_only() {
        let u = url(r#"{"a":1}"#).unwrap();
        let (base, frag) = u.split_once('#').unwrap();
        assert!(base.starts_with("https://"));
        assert!(
            !base.contains("v1="),
            "data must never be in the path or query"
        );
        assert!(frag.starts_with("v1="));
    }
}
