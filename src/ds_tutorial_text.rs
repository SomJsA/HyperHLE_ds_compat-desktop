//! PC instructions use semantic actions. The window exports the same parsed
//! assignments it uses for input, so labels also follow user remapping.
mod localized;

pub(crate) fn fallback_title(language: &str, id: &str) -> Option<&'static str> {
    if language.starts_with("ja") {
        localized::japanese_title(id)
    } else {
        None
    }
}

fn controller_fire_instruction(toggle:bool,primary:&str,chinese:bool)->String {
    match (chinese, toggle) {
        (true, true) => format!("LT 瞄准，{primary} 切换主副模式，RT 开火。"),
        (true, false) => format!("LT 瞄准，{primary} 主攻击，RT 副攻击。"),
        (false, true) => format!("Hold LT to aim, press {primary} to switch fire modes, and press RT to fire."),
        (false, false) => format!("Hold LT to aim, press {primary} for primary fire, or RT for secondary fire."),
    }
}
fn alternate_instruction(toggle:bool,hold:bool,primary:&str,chinese:bool)->String {
    let keyboard = match (chinese, hold) {
        (true, true) => "键鼠：瞄准时按住 Space 使用副模式，松开恢复主模式。\n手柄：",
        (true, false) => "键鼠：瞄准时按 Space 切换主副模式。\n手柄：",
        (false, true) => "While aiming, hold Space for secondary fire and release it for primary fire.\nGamepad: ",
        (false, false) => "While aiming, press Space to switch fire modes.\nGamepad: ",
    };
    format!("{keyboard}{}",controller_fire_instruction(toggle,primary,chinese))
}
/// Keep the catalog language for the shared zero-G card.  The old arm
/// always rebuilt Chinese, which painted CJK squares into an English card
/// and hard-coded L3 even though the physical gesture is LT+R3.
fn jump_caps(key: &str) -> Vec<String> {
    let display = if key.eq_ignore_ascii_case("CTRL") { "Ctrl" } else { key };
    vec!["Shift".into(), "Space".into(), "V".into(), display.into(), "LT".into(), "R3".into()]
}
fn zero_g_instruction(original: &str, key: &str, language: &str) -> (String, Vec<String>) {
    let keys = jump_caps(key);
    let key_display = &keys[3];
    let language = language.to_ascii_lowercase();
    if language.starts_with("zh") {
        (format!("瞄准能落脚的表面，按 Shift + Space、V 或 {} 跳跃。手柄按住 LT，再按 R3 或十字键上。", key_display), keys)
    } else if language.starts_with("en") {
        (format!("Aim at a walkable surface. Press Shift+Space, V or {} to jump. On a gamepad, hold LT and press R3 or D-pad Up.", key_display), keys)
    } else {
        // Japanese/other catalogs may already fall back to English, so keep
        // their effective body verbatim (only correcting a literal L3) and
        // show the two gamepad caps that are actually bound.
        (original.replace("L3", "R3"), vec!["LT".into(), "R3".into()])
    }
}
fn compact_jump_caps(language: &str) -> bool {
    !language.starts_with("zh") && !language.starts_with("en") && !localized::supported(language)
}

pub(crate) fn icon_keys(id: &str, language: &str) -> Vec<String> {
    let keys = base_content(id, "", language, false, crate::window::ds_independent_combat_enabled()).1;
    display_caps(id, language, keys)
}
pub(crate) fn icon_kind_for(id: &str, index: usize, language: &str) -> &'static str {
    if id == "QTE_PAD" { return "pad"; }
    if id == "TUTORIAL_ZERO_G_JUMP_TEXT" && compact_jump_caps(language) {
        return "pad";
    }
    icon_kind(id, index)
}

fn display_caps(id: &str, language: &str, mut caps: Vec<String>) -> Vec<String> {
    let style = crate::ds_frontend_controller::prompt_style();
    for (index, label) in caps.iter_mut().enumerate() {
        if icon_kind_for(id, index, language) == "pad" {
            *label = style.pad_label(label).to_owned();
        }
    }
    caps
}

pub(crate) fn content(id:&str,original:&str)->(String,Vec<String>) {
    content_for_language(id, original, &crate::ds_overlay_language::catalog().language)
}

// Localized sentences may use LT / RT next to punctuation or CJK text.
// Leave words and custom binding names such as START and ALT intact.
fn playstation_triggers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    let mut append = |word: &str| {
        out.push_str(match word { "LT" => "L2", "RT" => "R2", _ => word });
    };
    for (pos, ch) in text.char_indices() {
        if ch.is_ascii_alphanumeric() || ch == '_' { continue; }
        append(&text[start..pos]);
        start = pos + ch.len_utf8();
        append(&text[pos..start]);
    }
    append(&text[start..]);
    out
}

fn content_for_language(id: &str, original: &str, language: &str) -> (String, Vec<String>) {
    let (mut text, caps) = instruction_for_language(id, original, language);
    if crate::ds_frontend_controller::prompt_style() == crate::ds_frontend_controller::PromptStyle::PlayStation
        && (0..caps.len()).any(|i| icon_kind_for(id, i, language) == "pad") {
        // Localized instructions still use the canonical trigger names.
        text = playstation_triggers(&text);
    }
    (text, display_caps(id, language, caps))
}

fn instruction_for_language(id: &str, original: &str, language: &str) -> (String, Vec<String>) {
    let independent_combat = crate::window::ds_independent_combat_enabled();
    let translated = localized::supported(language);
    let (text, caps) = base_content(id, original, language, !translated, independent_combat);
    if translated {
        if let Some(body) = localized::body(language, id, &caps, crate::window::ds_pad_mode_toggle(),
            crate::window::ds_keyboard_alt_hold(), independent_combat) {
            return (body, caps);
        }
        if !caps.is_empty() {
            // An unexpected binding shape must still use PC instructions.
            return base_content(id, original, "en", true, independent_combat);
        }
    }
    (text, caps)
}

fn base_content(id: &str, original: &str, language: &str, render: bool, independent_combat: bool) -> (String, Vec<String>) {
    let chinese = language.starts_with("zh");
    // Resolve controller and key cap identities once for all catalogs. Avoid
    // building unused fallback sentences when only the icons are needed.
    macro_rules! instruction {
        ($zh:literal, $en:literal $(, $arg:expr)*) => {
            if !render { String::new() } else if chinese { format!($zh $(, $arg)*) } else { format!($en $(, $arg)*) }
        };
    }
    let k=|action:&str|crate::window::ds_prompt_key(action);
    let style = crate::ds_frontend_controller::prompt_style();
    let p=|action:&str|match crate::window::ds_prompt_button(action).as_str(){"LS"=>"L3".into(),"RS"=>"R3".into(),other=>style.pad_label(other).to_owned()};
    // R14 settings are independent. A tutorial must never tell players to
    // shoot with the button which currently selects mode without firing.
    let toggle=crate::window::ds_pad_mode_toggle();
    let fire=if toggle {"RT".to_owned()}else{p("primary")};
    let (text,keys):(String,Vec<String>)=match id {
        "TUTORIAL_MOVE_TEXT" => (instruction!("键鼠：{} {} {} {} 移动，向前自动跑动，瞄准时步行。\n手柄：左摇杆移动，向前推至边缘奔跑。", "Use {} {} {} {} to move. Move forward to run and aim to walk.\nGamepad: move with the left stick. Push it fully forward to run.", k("forward"),k("left"),k("back"),k("right")),vec![k("forward"),k("left"),k("back"),k("right"),"左摇杆".into()]),
        "TUTORIAL_LOOK_TEXT" | "TUTORIAL_REMOTE_SAW_TEXT" | "TUTORIAL_CORER_BEAM_TEXT" => (instruction!("移动鼠标／手柄右摇杆控制视角或武器方向。", "Move the mouse or the right stick to look around or steer the weapon."),vec!["鼠标".into(),"右摇杆".into()]),
        "TUTORIAL_AIM_TEXT" => (instruction!("键鼠：鼠标右键举枪并瞄准电源箱，左键开火。\n手柄：{}", "Hold the right mouse button to aim at the power box, and left-click to fire.\nGamepad: {}", controller_fire_instruction(toggle,&p("primary"),chinese)),vec!["鼠标右键".into(),"鼠标左键".into(),"LT".into(),p("primary"),"RT".into()]),
        "TUTORIAL_FIRE_TEXT" | "TUTORIAL_CORER_TEXT" | "TUTORIAL_SAW_SHOT_TEXT" => (instruction!("瞄准后按鼠标左键／手柄 {} 开火。瞄准敌人的肢体，杀起来更快。", "While aiming, left-click or press {} on the gamepad to fire. Aim for enemy limbs.", fire),vec!["鼠标左键".into(),fire]),
        "TUTORIAL_ALT_FIRE_PC_TEXT" | "TUTORIAL_ALT_FIRE_TEXT" | "TUTORIAL_TILT_BUTTON" => (if render { alternate_instruction(toggle,crate::window::ds_keyboard_alt_hold(),&p("primary"),chinese) } else { String::new() },vec!["Space".into(),"LT".into(),p("primary"),"RT".into()]),
        "TUTORIAL_KINESIS_TEXT" => (instruction!("对准物体，按 {}／手柄 {} 使用动态牵引。瞄准后按鼠标左键／{} 发射物体。", "Aim at an object and press {} or {} on the gamepad to grab it with kinesis. Aim and left-click or press {} to throw it.", k("kinesis"),p("kinesis"),fire),vec![k("kinesis"),p("kinesis"),"鼠标左键".into(),fire]),
        "TUTORIAL_STASIS_TEXT" => (instruction!("瞄准门，按 {}／手柄 {} 发射静滞能量。", "Aim at the door and press {} or {} on the gamepad to fire stasis.", k("stasis"),p("stasis")),vec![k("stasis"),p("stasis")]),
        "TUTORIAL_RELOAD_TEXT" => (instruction!("按 {}／手柄 {} 装弹。", "Press {} or {} on the gamepad to reload.", k("reload"),p("reload")),vec![k("reload"),p("reload")]),
        "TUTORIAL_MELEE_TEXT" if independent_combat => {
            let open = k("interact");
            let pad_open = p("interact");
            let pad_open_alt = p("melee");
            let pad_saw = p("primary");
            (
                instruction!(
                    "电源箱出现互动圆环时按 {} 或手柄 {}／{}。收枪后，用鼠标左键／{} 锯击，或用鼠标中键／RT 踩踏。",
                    "Use {} or gamepad {} / {} for the power box's interact ring. With your weapon lowered, left-click / {} to saw or middle-click / RT to stomp.",
                    open, pad_open, pad_open_alt, pad_saw
                ),
                vec![open, pad_open, pad_open_alt, "鼠标左键".into(), pad_saw, "MMB".into(), "RT".into()],
            )
        }
        "TUTORIAL_PLASMA_SAW_TEXT" if independent_combat => {
            let pad_saw = p("primary");
            (
                instruction!(
                    "收枪后，按鼠标左键或手柄 {} 挥动等离子锯。",
                    "Lower your weapon and left-click or press {} on the gamepad to swing the Plasma Saw.",
                    pad_saw
                ),
                vec!["鼠标左键".into(), pad_saw],
            )
        }
        "TUTORIAL_STOMP_TEXT" if independent_combat => (
            instruction!(
                "收枪并靠近目标，按鼠标中键或手柄 RT 踩踏。",
                "Lower your weapon and middle-click or press RT to stomp."
            ),
            vec!["MMB".into(), "RT".into()],
        ),
        "TUTORIAL_MELEE_TEXT" => (instruction!("靠近电源箱，按 {}／手柄 {} 打开箱子，再按 {}／{} 挥动等离子锯。", "Approach the power box and open it with {} or gamepad {}. Then press {} or gamepad {} to swing the Plasma Saw.", k("interact"),p("interact"),k("melee"),p("melee")),vec![k("interact"),p("interact"),k("melee"),p("melee")]),
        "TUTORIAL_PLASMA_SAW_TEXT" => (instruction!("按 {}／手柄 {} 挥动等离子锯。", "Press {} or {} on the gamepad to swing the Plasma Saw.", k("melee"),p("melee")),vec![k("melee"),p("melee")]),
        "TUTORIAL_STOMP_TEXT" => (instruction!("靠近目标，按 {}／手柄 {} 踩踏。", "Approach the target and press {} or {} on the gamepad to stomp.", k("interact"),p("interact")),vec![k("interact"),p("interact")]),
        "TUTORIAL_QUICK_TURN_TEXT" => (instruction!("按 {}／手柄 {} 快速转身 180 度。", "Press {} or {} on the gamepad to turn 180 degrees.", k("quick_turn"),p("quick_turn")),vec![k("quick_turn"),p("quick_turn")]),
        "TUTORIAL_LOCATOR_TEXT" => {
            let mut keys=crate::window::ds_locator_prompt_keys();
            let text=instruction!("按 {}／手柄 {} 显示定位路线及当前任务。", "Press {} or {} on the gamepad to show the locator route and current objective.", keys.join(" / "),p("locator"));
            keys.push(p("locator")); (text,keys)
        },
        "TUTORIAL_BENCH_TEXT" | "TUTORIAL_STORE_TEXT" => {
            let hint = match (chinese, id) {
                (true, "TUTORIAL_BENCH_TEXT") => "使用能量节点升级 RIG 和武器。",
                (true, _) => "购买护服、弹药和能量节点。",
                (false, "TUTORIAL_BENCH_TEXT") => "Use Power Nodes to upgrade your RIG and weapons.",
                (false, _) => "Buy suits, ammunition, and Power Nodes.",
            };
            (instruction!("靠近设施，按 {}／手柄 {} 打开界面。\n{}", "Approach the station and press {} or {} on the gamepad to use it.\n{}", k("interact"),p("interact"),hint),vec![k("interact"),p("interact")])
        },
        "TUTORIAL_WEAPON_SELECT_TEXT" => (instruction!("{} 等离子切割器 / {} 切割锯 / {} 线性枪 / {} 岩石取芯器 / {} 大脉冲。\n手柄 ↑等离子 / →切割锯 / ↓线性枪 / ←岩石；长按任一方向约450ms选大脉冲。", "{} Plasma Cutter / {} Ripper / {} Line Gun / {} Core Extractor / {} Heavy Pulse Rifle.\nD-pad: up for Plasma Cutter, right for Ripper, down for Line Gun, left for Core Extractor. Hold any direction to select the Heavy Pulse Rifle.", k("weapon1"),k("weapon2"),k("weapon3"),k("weapon4"),k("weapon5")),vec![k("weapon1"),k("weapon2"),k("weapon3"),k("weapon4"),k("weapon5"),"十字键".into()]),
        "TUTORIAL_ZERO_G_JUMP_TEXT" if localized::supported(language) => {
            // The stock translations describe shaking a phone. Preserve the
            // keyboard binding and both controller routes for each language.
            (String::new(), jump_caps(&k("zero_gravity_jump")))
        }
        "TUTORIAL_ZERO_G_JUMP_TEXT" => zero_g_instruction(original, &k("zero_gravity_jump"), language),
        _ => (original.to_owned(),Vec::new()),
    };(text,keys)
}

/// The device category belongs to the action, never to the label: keyboard A
/// and controller A must remain visually different after remapping.
pub(crate) fn icon_kind(id:&str,index:usize)->&'static str {
    if id=="TUTORIAL_LOCATOR_TEXT" { return if index<crate::window::ds_locator_prompt_keys().len(){"key"}else{"pad"}; }
    let kinds:&[&str]=match id {
        "TUTORIAL_MOVE_TEXT"=>&["key","key","key","key","stick"],
        "TUTORIAL_LOOK_TEXT"|"TUTORIAL_REMOTE_SAW_TEXT"|"TUTORIAL_CORER_BEAM_TEXT"=>&["mouse","stick"],
        "TUTORIAL_AIM_TEXT"=>&["mouse","mouse","pad","pad","pad"],
        "TUTORIAL_FIRE_TEXT"|"TUTORIAL_CORER_TEXT"|"TUTORIAL_SAW_SHOT_TEXT"=>&["mouse","pad"],
        "TUTORIAL_ALT_FIRE_PC_TEXT"|"TUTORIAL_ALT_FIRE_TEXT"|"TUTORIAL_TILT_BUTTON"=>&["key","pad","pad","pad"],
        "TUTORIAL_KINESIS_TEXT"=>&["key","pad","mouse","pad"],
        "TUTORIAL_MELEE_TEXT" if crate::window::ds_independent_combat_enabled()=>&["key","pad","pad","mouse","pad","key","pad"],
        "TUTORIAL_MELEE_TEXT"=>&["key","pad","key","pad"],
        "TUTORIAL_PLASMA_SAW_TEXT" if crate::window::ds_independent_combat_enabled()=>&["mouse","pad"],
        "TUTORIAL_STOMP_TEXT" if crate::window::ds_independent_combat_enabled()=>&["mouse","pad"],
        "TUTORIAL_WEAPON_SELECT_TEXT"=>&["key","key","key","key","key","dpad"],
        "TUTORIAL_ZERO_G_JUMP_TEXT"=>&["key","key","key","key","pad","pad"],
        _=>&["key","pad"],
    };kinds.get(index).copied().unwrap_or("key")
}
#[cfg(test)] mod tests {
    use super::*;
    #[test]
    fn trigger_names_do_not_corrupt_words() {
        assert_eq!(playstation_triggers("DEFAULT ASSAULT START ALT CTRL X_RT LT RT，按LT＋RT。"),
                   "DEFAULT ASSAULT START ALT CTRL X_RT L2 R2，按L2＋R2。");
    }
    #[test] fn fire_tutorial_preserves_all_four_r14_mode_combinations(){
        for toggle in [false,true] {for hold in [false,true] {
            let text=alternate_instruction(toggle,hold,"Y",true);
            assert!(text.contains(if hold {"按住 Space"}else{"按 Space 切换"}));
            assert!(text.contains(if toggle {"Y 切换主副模式，RT 开火"}else{"Y 主攻击，RT 副攻击"}));
            assert!(!text.contains(if toggle {"Y 主攻击"}else{"Y 切换主副模式"}));
        }}
    }
    #[test] fn keyboard_and_controller_a_are_distinct(){
        assert_eq!(icon_kind("TUTORIAL_MOVE_TEXT",1),"key");
        assert_eq!(icon_kind("TUTORIAL_MELEE_TEXT",1),"pad");
    }
    #[test] fn pc_control_tutorials_do_not_instruct_touch_or_tilt(){
        for id in ["MOVE","LOOK","AIM","FIRE","MELEE","STASIS","KINESIS","LOCATOR","RELOAD","ALT_FIRE","WEAPON_SELECT","ZERO_G_JUMP"]{
            let(t,icons)=content_for_language(&format!("TUTORIAL_{id}_TEXT"),"触摸屏幕","zh-tieba");
            for forbidden in ["点击屏幕","滑动屏幕","摇晃设备","倾斜设备","触摸屏幕"]{assert!(!t.contains(forbidden),"{id}: {t}");}
            assert!(!icons.is_empty());
        }
    }
    #[test] fn every_pc_control_override_uses_readable_english_and_keeps_its_caps() {
        let ids = ["MOVE_TEXT","LOOK_TEXT","REMOTE_SAW_TEXT","CORER_BEAM_TEXT","AIM_TEXT",
            "FIRE_TEXT","CORER_TEXT","SAW_SHOT_TEXT","ALT_FIRE_PC_TEXT","ALT_FIRE_TEXT",
            "TILT_BUTTON","KINESIS_TEXT","STASIS_TEXT","RELOAD_TEXT","MELEE_TEXT",
            "PLASMA_SAW_TEXT","STOMP_TEXT","QUICK_TURN_TEXT","LOCATOR_TEXT","BENCH_TEXT",
            "STORE_TEXT","WEAPON_SELECT_TEXT","ZERO_G_JUMP_TEXT"];
        let latin = include_bytes!("../touchHLE_fonts/LiberationSans-Regular.ttf");
        let font = crate::font::Font::from_vec(latin.to_vec()).unwrap();
        for id in ids {
            let id = format!("TUTORIAL_{id}");
            let (en, caps) = content_for_language(&id, "UNCHANGED", "en-original");
            let (zh, zh_caps) = content_for_language(&id, "UNCHANGED", "zh-tieba");
            assert_ne!(en, "UNCHANGED", "{id}");
            assert!(en.is_ascii() && en.chars().filter(|c| !c.is_whitespace())
                .all(|c| font.glyph_id_for_char(c as u16).0 != 0), "{id}: {en}");
            assert!(zh.chars().any(|c| !c.is_ascii()), "{id}: {zh}");
            assert_eq!(caps, zh_caps, "{id}");
            assert!(!caps.is_empty(), "{id}");
            for language in ["fr-original", "de-original", "it-original", "es-original", "ja-original", "ko-original"] {
                let (local, keys) = content_for_language(&id, "UNCHANGED", language);
                assert!(local != "UNCHANGED" && !local.is_empty() && local != en, "{language} {id}");
                assert_eq!(keys, caps, "{language} {id}");
                assert_eq!(icon_keys(&id, language), caps);
                assert!(local.chars().all(|c| !(0x4e00..=0x9fff).contains(&(c as u32))) || language == "ja-original");
                for (index, label) in keys.iter().enumerate() {
                    assert_eq!(icon_kind_for(&id, index, language), icon_kind_for(&id, index, "en-original"));
                    if icon_kind(&id, index) == "pad" {
                        assert!(local.contains(label), "{language} {id} {label} {local}");
                    }
                }
            }
        }
    }
    #[test] fn zero_g_card_follows_english_catalog_and_uses_r3(){
        let english="Aim at a walkable surface, then press Shift+Space, V or Ctrl; on a gamepad hold LT and press L3 for a Zero-G jump.";
        let(text,keys)=zero_g_instruction(english,"Ctrl","en-original");
        assert!(text.contains("gamepad"),"{text}");
        assert!(text.contains("R3"),"{text}");
        assert!(!text.contains("L3"),"{text}");
        assert!(keys.iter().any(|k|k=="R3"));
        assert!(!keys.iter().any(|k|k=="L3"));
        assert_eq!(icon_kind_for("TUTORIAL_ZERO_G_JUMP_TEXT",4,"en-original"),"pad");
        assert_eq!(icon_kind_for("TUTORIAL_ZERO_G_JUMP_TEXT",5,"en-original"),"pad");
    }
    #[test] fn zero_g_language_id_beats_unrelated_original_wording(){
        let old_wording="Hold the left trigger and click the right stick to jump.";
        let(text,keys)=zero_g_instruction(old_wording,"Ctrl","en-original");
        assert!(text.contains("Aim at a walkable surface"),"{text}");
        assert!(text.contains("R3"),"{text}");
        assert!(keys.iter().any(|k|k=="R3"));
    }
    #[test] fn zero_g_chinese_branch_has_r3_and_custom_key_slot(){
        let(text,keys)=zero_g_instruction("瞄准能落脚的表面。","H","zh-tieba");
        assert!(text.contains("R3"),"{text}");
        assert!(!text.contains("L3"),"{text}");
        assert!(text.contains("H"),"{text}");
        assert!(keys.iter().any(|k|k=="R3"));
        assert!(keys.iter().any(|k|k=="H"));
    }
    #[test] fn zero_g_japanese_keeps_kanji_body_and_uses_r3_caps(){
        let japanese="着地できる面を狙い、LT+L3で零重力ジャンプ。";
        let(text,keys)=zero_g_instruction(japanese,"Ctrl","ja-original");
        assert_eq!(text,"着地できる面を狙い、LT+R3で零重力ジャンプ。");
        assert!(text.contains("着地"));
        assert!(!text.contains("瞄准"));
        assert_eq!(keys,vec!["LT".to_string(),"R3".to_string()]);
        let (localized, caps) = content_for_language("TUTORIAL_ZERO_G_JUMP_TEXT", japanese, "ja-original");
        assert!(localized.contains("着地") && localized.contains("R3") && !localized.contains("L3"));
        assert_eq!(caps, icon_keys("TUTORIAL_ZERO_G_JUMP_TEXT", "ja-original"));
        assert_eq!(icon_kind_for("TUTORIAL_ZERO_G_JUMP_TEXT",0,"ja-original"),"key");
        assert_eq!(icon_kind_for("TUTORIAL_ZERO_G_JUMP_TEXT",5,"ja-original"),"pad");
    }
    #[test] fn zero_g_other_language_preserves_effective_fallback_body(){
        let french="Visez une surface pour sauter en apesanteur.";
        let(text,keys)=zero_g_instruction(french,"Ctrl","fr-original");
        assert_eq!(text,french);
        assert_eq!(keys,vec!["LT".to_string(),"R3".to_string()]);
    }
}
