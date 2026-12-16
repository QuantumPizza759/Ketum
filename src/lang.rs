use std::{collections::HashMap, fs, path::PathBuf};

const BUILTIN: [(&str, &str); 2] = [
    ("tr", include_str!("../lang/tr.ini")),
    ("en", include_str!("../lang/en.ini")),
];

pub struct Lang {
    pub code: String,
    pub list: Vec<(String, String)>,
    map: HashMap<String, String>,
    base: PathBuf,
}

fn parse(text: &str) -> HashMap<String, String> {
    text.trim_start_matches('\u{feff}').lines().map(str::trim)
        .filter(|l| !l.starts_with([';', '#', '[']))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

impl Lang {
    pub fn load(base: PathBuf) -> Self {
        let dir = base.join("lang");
        let _ = fs::create_dir_all(&dir);
        for (code, text) in BUILTIN {
            let p = dir.join(format!("{code}.ini"));
            if !p.exists() { let _ = fs::write(p, text); }
        }
        let mut list: Vec<(String, String)> = fs::read_dir(&dir).into_iter().flatten().flatten()
            .filter_map(|f| {
                let p = f.path();
                if !p.extension()?.eq_ignore_ascii_case("ini") { return None; }
                let code = p.file_stem()?.to_str()?.to_string();
                let name = parse(&fs::read_to_string(&p).ok()?).remove("_name").unwrap_or_else(|| code.clone());
                Some((code, name))
            })
            .collect();
        list.sort();
        let code = fs::read_to_string(base.join("dil.txt")).unwrap_or_else(|_| "tr".into());
        let mut lang = Self { code: String::new(), list, map: HashMap::new(), base };
        lang.set(code.trim());
        lang
    }

    pub fn set(&mut self, code: &str) {
        let mut map = BUILTIN.iter().find(|b| b.0 == code).map(|b| parse(b.1)).unwrap_or_default();
        if let Ok(text) = fs::read_to_string(self.base.join("lang").join(format!("{code}.ini"))) {
            map.extend(parse(&text));
        }
        self.map = map;
        self.code = code.to_string();
        let _ = fs::write(self.base.join("dil.txt"), code);
    }

    /// Çevirisi yoksa Türkçe metnin kendisini döndürür.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.map.get(key).map_or(key, |v| v.as_str())
    }
}
