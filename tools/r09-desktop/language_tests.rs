//! Pure launcher checks. No device, process launch, system settings or game files.
use super::*;
use serde_json::json;
use std::ffi::OsStr;

fn linux(vars: &[(&str, &str)]) -> Language {
    unix_language(&|key| vars.iter().find(|(name, _)| *name == key).map(|(_, v)| v.to_string()))
}

#[test]
fn linux_message_preference_and_locale_fallback() {
    let vars = [
        ("LANGUAGE", "pt_BR:fr_CA:zh_TW"),
        ("LC_ALL", "de_DE.UTF-8"),
        ("LC_MESSAGES", "ko_KR"),
        ("LANG", "zh-Hant-HK"),
    ];
    assert_eq!(linux(&vars).code, "fr");
    assert_eq!(linux(&vars[1..]).code, "de");
    assert_eq!(linux(&vars[2..]).code, "ko");
    assert_eq!(linux(&vars[3..]).code, "zh");
    assert_eq!(linux(&[("LANGUAGE", "zh"), ("LC_ALL", "C")]), ENGLISH);
    assert_eq!(linux(&[("LC_ALL", ""), ("LANG", "it_IT@euro")]).code, "it");
    assert_eq!(linux(&[("LANG", "ja-JP")]).code, "ja");
    assert_eq!(linux(&[("LANG", "pt-BR")]), ENGLISH);
    assert_eq!(linux(&[]), ENGLISH);
}

#[test]
fn apple_app_preference_wins_then_global_languages() {
    let app = apple_language(|domain| Some(match domain {
        "io.github.somjsa.DeadSpaceMobile" => "(\n   \"zh-Hant-HK\",\n   \"en-US\"\n)",
        "-g" => "(it, en)",
        _ => panic!("unknown preference domain"),
    }.to_owned()));
    assert_eq!(app.unwrap().bank, "CHS_CN");
    let global = apple_language(|domain| (domain == "-g").then(|| "(es-419, en)".to_owned()));
    assert_eq!(global.unwrap().bank, "SPA_ES");
    assert!(apple_language(|_| None).is_none());
}

#[test]
fn saved_language_and_ui_override_are_independent_and_reversible() {
    let mut settings = json!({"resource":"existing","display_mode":"original","fps":"off"});
    let device = parse("fr-FR").unwrap();
    let defaults = Selection::resolve(&settings, device, |_| None);
    assert_eq!((defaults.ui, defaults.game.code, defaults.hd), ("en", "fr", true));
    set_preference(&mut settings, "--ui-language", "zh").unwrap();
    set_preference(&mut settings, "--language", "es").unwrap();
    set_preference(&mut settings, "--hd-text", "off").unwrap();
    let saved: Value = serde_json::from_str(&settings.to_string()).unwrap();
    let explicit = Selection::resolve(&saved, device, |_| None);
    assert_eq!((explicit.ui, explicit.game.code, explicit.hd), ("zh", "es", false));
    assert_eq!(explicit.tr("Launch game"), "启动游戏");
    let process = Selection::resolve(&saved, device, |key| match key {
        "TOUCHHLE_DS_UI_LANGUAGE" => Some("en".into()),
        "TOUCHHLE_DS_PLAY_LANGUAGE" => Some("KOR_KR".into()),
        "TOUCHHLE_DS_TEXT_LANGUAGE" => Some("zh-tieba".into()),
        "TOUCHHLE_DS_HD_TEXT" => Some("1".into()),
        _ => None,
    });
    assert_eq!((process.ui, process.game.code, process.hd), ("en", "ko", true));
    assert!(set_preference(&mut settings, "--language", "xx").is_err());
    assert_eq!(settings, saved);
    set_preference(&mut settings, "--ui-language", "auto").unwrap();
    set_preference(&mut settings, "--language", "auto").unwrap();
    let follows = Selection::resolve(&settings, device, |_| None);
    assert_eq!((follows.ui, follows.game.code), ("en", "fr"));
    let changed = Selection::resolve(&settings, parse("zh-CN").unwrap(), |_| None);
    assert_eq!((changed.ui, changed.game.code), ("zh", "zh"));
    assert_eq!(settings["resource"], "existing");
    assert_eq!(settings["display_mode"], "original");
    assert_eq!(settings["fps"], "off");
}

#[test]
fn managed_child_uses_same_native_bank_in_both_hd_modes() {
    for (tag, bank, preferred, overlay) in [
        ("zh_TW.UTF-8", "CHS_CN", "zh-Hans,zh", "zh-tieba"),
        ("en-GB", "ENG_US", "en-US,en", "en-original"),
        ("fr-CA", "FRE_FR", "fr-FR,fr", "fr-original"),
        ("DE_at", "GER_DE", "de-DE,de", "de-original"),
        ("it", "ITA_IT", "it-IT,it", "it-original"),
        ("ko", "KOR_KR", "ko-KR,ko", "ko-original"),
        ("es-419", "SPA_ES", "es-ES,es", "es-original"),
        ("ja-JP", "ENG_US", "en-US,en", "ja-original"),
    ] {
        for hd in [false, true] {
            let selection = Selection::resolve(&json!({"hd_text":hd}), parse(tag).unwrap(), |_| None);
            let mut child = Command::new("never-spawned");
            selection.apply(&mut child);
            let expected = format!("--preferred-languages={preferred}");
            assert!(child.get_args().eq([OsStr::new(&expected)]));
            let entry = |key: &str| child.get_envs()
                .find(|(name, _)| *name == OsStr::new(key))
                .expect("missing managed environment entry").1.and_then(OsStr::to_str);
            assert_eq!(entry("TOUCHHLE_DS_PLAY_LANGUAGE"), Some(bank));
            assert_eq!(entry("TOUCHHLE_DS_TEXT_LANGUAGE"), Some(overlay));
            assert_eq!(entry("TOUCHHLE_DS_UI_LANGUAGE"), Some(if bank == "CHS_CN" { "zh" } else { "en" }));
            assert_eq!(entry("TOUCHHLE_DS_NATIVE_TEXT_PATCH"), Some(if hd && bank == "CHS_CN" { "1" } else { "0" }));
            assert_eq!(entry("TOUCHHLE_DS_TEXT_BANK"), None);
            assert_eq!(entry("TOUCHHLE_DS_TEXT_FALLBACK_BANK"), None);
            for key in OVERLAYS {
                assert_eq!(entry(key), hd.then_some("1"));
            }
        }
    }
}
