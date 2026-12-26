//! Localized PC instructions. Reuse the actual keyboard, mouse and controller
//! caps, including remaps, from the parent. Never show the mobile gesture in
//! place of a PC binding. Unhandled catalog entries retain their original text.

#[derive(Clone, Copy)]
enum Language {
    French,
    German,
    Italian,
    Spanish,
    Japanese,
    Korean,
}

impl Language {
    fn parse(id: &str) -> Option<Self> {
        let iso = id.split(['-', '_']).next()?;
        Some(match iso {
            "fr" => Self::French,
            "de" => Self::German,
            "it" => Self::Italian,
            "es" => Self::Spanish,
            "ja" => Self::Japanese,
            "ko" => Self::Korean,
            _ => return None,
        })
    }
}

// Compile-time checked placeholders let each translation reorder the same
// physical buttons without replacing any part of a user-defined key label.
macro_rules! line {
    ($lang:expr, fr $fr:literal, de $de:literal, it $it:literal,
        es $es:literal, ja $ja:literal, ko $ko:literal $(,)?) => {
        match $lang {
            Language::French => format!($fr),
            Language::German => format!($de),
            Language::Italian => format!($it),
            Language::Spanish => format!($es),
            Language::Japanese => format!($ja),
            Language::Korean => format!($ko),
        }
    };
}

fn pad_fire(lang: Language, primary: &str, toggle: bool) -> String {
    if toggle {
        line!(lang,
            fr "Manette : visez avec LT, changez de mode avec {primary} et tirez avec RT.",
            de "Controller: Mit LT zielen, mit {primary} den Modus wechseln und mit RT feuern.",
            it "Controller: mira con LT, cambia modalità con {primary} e spara con RT.",
            es "Mando: apunta con LT, cambia de modo con {primary} y dispara con RT.",
            ja "パッド：LTで狙い、{primary}でモード切替、RTで射撃。",
            ko "패드에서는 LT로 조준하고 {primary}로 모드를 바꾼 뒤 RT로 발사하세요.",
        )
    } else {
        line!(lang,
            fr "Manette : visez avec LT. Tir principal avec {primary}, tir secondaire avec RT.",
            de "Controller: Mit LT zielen. Primärfeuer mit {primary}, Sekundärfeuer mit RT.",
            it "Controller: mira con LT. Fuoco primario con {primary}, secondario con RT.",
            es "Mando: apunta con LT. Disparo principal con {primary}, secundario con RT.",
            ja "パッド：LTで狙い、{primary}で通常射撃、RTで特殊射撃。",
            ko "패드에서는 LT로 조준하세요. {primary}는 기본 사격, RT는 보조 사격입니다.",
        )
    }
}

pub(super) fn supported(id: &str) -> bool {
    Language::parse(id).is_some()
}

pub(super) fn body(
    language: &str,
    id: &str,
    caps: &[String],
    toggle: bool,
    hold: bool,
    independent_combat: bool,
) -> Option<String> {
    let lang = Language::parse(language)?;
    Some(match (id, caps) {
        ("TUTORIAL_MOVE_TEXT", [up, left, down, right, _]) => line!(lang,
            fr "Déplacez-vous avec {up} {left} {down} {right}. Avancez pour courir, visez pour marcher.\nManette : poussez le stick gauche à fond vers l’avant pour courir.",
            de "Mit {up} {left} {down} {right} bewegen. Vorwärts laufen, beim Zielen gehen.\nController: Zum Rennen den linken Stick ganz nach vorn drücken.",
            it "Muoviti con {up} {left} {down} {right}. Avanza per correre, mira per camminare.\nController: spingi la levetta sinistra tutta in avanti per correre.",
            es "Muévete con {up} {left} {down} {right}. Avanza para correr y apunta para caminar.\nMando: empuja la palanca izquierda a fondo hacia delante para correr.",
            ja "{up} {left} {down} {right}で移動。前進すると走り、照準中は歩きます。\nパッド：左スティックで移動。前に大きく倒すと走ります。",
            ko "{up} {left} {down} {right}로 이동하세요. 앞으로 가면 달리고 조준할 때는 걷습니다.\n패드에서는 왼쪽 스틱으로 이동하고 앞으로 끝까지 밀면 달립니다.",
        ),
        (
            "TUTORIAL_LOOK_TEXT" | "TUTORIAL_REMOTE_SAW_TEXT" | "TUTORIAL_CORER_BEAM_TEXT",
            [_, _],
        ) => line!(lang,
            fr "Déplacez la souris ou le stick droit pour regarder autour de vous ou diriger votre arme.",
            de "Mit der Maus oder dem rechten Stick die Blickrichtung oder die Waffe steuern.",
            it "Muovi il mouse o la levetta destra per guardarti intorno o dirigere l’arma.",
            es "Mueve el ratón o la palanca derecha para mirar alrededor o dirigir el arma.",
            ja "マウスまたは右スティックで視点や武器の向きを変えます。",
            ko "마우스나 오른쪽 스틱으로 시점이나 무기 방향을 바꾸세요.",
        ),
        ("TUTORIAL_AIM_TEXT", [_, _, _, primary, _]) => {
            let pad = pad_fire(lang, primary, toggle);
            line!(lang,
                fr "Maintenez le bouton droit pour viser le boîtier électrique. Faites un clic gauche pour tirer.\n{pad}",
                de "Mit gedrückter rechter Maustaste auf den Stromkasten zielen. Mit links feuern.\n{pad}",
                it "Tieni premuto il tasto destro per mirare al quadro elettrico. Fai clic con il sinistro per sparare.\n{pad}",
                es "Mantén el botón derecho para apuntar a la caja eléctrica. Haz clic izquierdo para disparar.\n{pad}",
                ja "右ボタンを押しながら電源ボックスを狙い、左クリックで射撃します。\n{pad}",
                ko "마우스 오른쪽 버튼을 누른 채 전력 상자를 조준하고 왼쪽 버튼으로 발사하세요.\n{pad}",
            )
        }
        ("TUTORIAL_FIRE_TEXT" | "TUTORIAL_CORER_TEXT" | "TUTORIAL_SAW_SHOT_TEXT", [_, fire]) => {
            line!(lang,
                fr "Visez les membres de l’ennemi. Tirez avec le bouton gauche ou {fire} sur la manette.",
                de "Auf die Gliedmaßen zielen. Mit der linken Maustaste oder {fire} am Controller feuern.",
                it "Mira agli arti del nemico. Spara con il tasto sinistro o con {fire} sul controller.",
                es "Apunta a las extremidades. Dispara con el botón izquierdo o con {fire} en el mando.",
                ja "敵の手足を狙い、左クリックまたはパッドの{fire}で射撃します。",
                ko "적의 팔다리를 조준한 뒤 마우스 왼쪽 버튼이나 패드의 {fire}로 발사하세요.",
            )
        }
        (
            "TUTORIAL_ALT_FIRE_PC_TEXT" | "TUTORIAL_ALT_FIRE_TEXT" | "TUTORIAL_TILT_BUTTON",
            [space, _, primary, _],
        ) => {
            let pad = pad_fire(lang, primary, toggle);
            if hold {
                line!(lang,
                    fr "En visant, maintenez {space} pour le tir secondaire. Relâchez pour revenir au tir principal.\n{pad}",
                    de "Beim Zielen {space} für Sekundärfeuer halten. Loslassen für Primärfeuer.\n{pad}",
                    it "Mentre miri, tieni premuto {space} per il fuoco secondario. Rilascia per tornare al primario.\n{pad}",
                    es "Al apuntar, mantén {space} para el disparo secundario. Suelta para volver al principal.\n{pad}",
                    ja "照準中に{space}を押している間は特殊射撃、離すと通常射撃に戻ります。\n{pad}",
                    ko "조준 중 {space}를 누르고 있으면 보조 사격으로, 놓으면 기본 사격으로 돌아갑니다.\n{pad}",
                )
            } else {
                line!(lang,
                    fr "En visant, appuyez sur {space} pour changer de mode de tir.\n{pad}",
                    de "Beim Zielen mit {space} den Feuermodus wechseln.\n{pad}",
                    it "Mentre miri, premi {space} per cambiare modalità di fuoco.\n{pad}",
                    es "Al apuntar, pulsa {space} para cambiar el modo de disparo.\n{pad}",
                    ja "照準中に{space}を押すと射撃モードが切り替わります。\n{pad}",
                    ko "조준 중 {space}를 눌러 사격 모드를 바꾸세요.\n{pad}",
                )
            }
        }
        ("TUTORIAL_KINESIS_TEXT", [key, button, _, fire]) => line!(lang,
            fr "Visez un objet et saisissez-le par télékinésie avec {key} ou {button} sur la manette. Lancez-le avec le bouton gauche ou {fire}.",
            de "Ein Objekt anvisieren und mit {key} oder {button} am Controller per Kinese greifen. Mit Linksklick oder {fire} werfen.",
            it "Mira a un oggetto e afferralo con la telecinesi usando {key} o {button} sul controller. Lancialo con il tasto sinistro o {fire}.",
            es "Apunta al objeto y usa {key} o {button} en el mando para cogerlo con cinética. Lánzalo con el botón izquierdo o {fire}.",
            ja "物に狙いをつけ、{key}またはパッドの{button}でキネシスを使ってつかみます。左クリックまたは{fire}で投げます。",
            ko "물체를 조준하고 {key} 또는 패드의 {button}로 키네시스를 사용해 잡으세요. 왼쪽 클릭이나 {fire}로 던집니다.",
        ),
        ("TUTORIAL_STASIS_TEXT", [key, button]) => line!(lang,
            fr "Visez la porte et activez la stase avec {key} ou {button} sur la manette.",
            de "Die Tür anvisieren und mit {key} oder {button} am Controller Stase einsetzen.",
            it "Mira alla porta e usa la stasi con {key} o {button} sul controller.",
            es "Apunta a la puerta y usa la estabilización con {key} o {button} en el mando.",
            ja "ドアを狙い、{key}またはパッドの{button}でステイシスを使います。",
            ko "문을 조준하고 {key} 또는 패드의 {button}로 스테이시스를 사용하세요.",
        ),
        ("TUTORIAL_RELOAD_TEXT", [key, button]) => line!(lang,
            fr "Rechargez avec {key} ou {button} sur la manette.",
            de "Mit {key} oder {button} am Controller nachladen.",
            it "Ricarica con {key} o {button} sul controller.",
            es "Recarga con {key} o {button} en el mando.",
            ja "{key}またはパッドの{button}でリロードします。",
            ko "{key} 또는 패드의 {button}로 재장전하세요.",
        ),
        ("TUTORIAL_MELEE_TEXT", [open, pad_open, pad_open_alt, _, pad_saw, _, pad_stomp]) => line!(lang,
            fr "Utilisez {open} ou {pad_open} / {pad_open_alt} sur le boîtier. Arme baissée, sciez avec le clic gauche ou {pad_saw}. Piétinez avec le clic molette ou {pad_stomp}.",
            de "Stromkasten mit {open} oder {pad_open} / {pad_open_alt} öffnen. Waffe senken und mit Linksklick oder {pad_saw} sägen, mit Mittelklick oder {pad_stomp} stampfen.",
            it "Apri il quadro con {open} o {pad_open} / {pad_open_alt}. Abbassa l'arma. Usa il clic sinistro o {pad_saw} per segare, quello centrale o {pad_stomp} per calpestare.",
            es "Abre el cuadro con {open} o {pad_open} / {pad_open_alt}. Baja el arma. Usa el clic izquierdo o {pad_saw} para serrar y el central o {pad_stomp} para pisotear.",
            ja "電源ボックスは{open}か{pad_open}／{pad_open_alt}で開く。武器を下げて左クリックか{pad_saw}でソー攻撃、中央クリックか{pad_stomp}で踏みつけ。",
            ko "전력 상자는 {open} 또는 {pad_open} / {pad_open_alt}로 여세요. 무기를 내린 뒤 왼쪽 클릭이나 {pad_saw}로 톱을 휘두르고, 가운데 클릭이나 {pad_stomp}로 짓밟으세요.",
        ),
        ("TUTORIAL_PLASMA_SAW_TEXT", [_, button]) if independent_combat => line!(lang,
            fr "Baissez votre arme et faites un clic gauche ou appuyez sur {button} pour manier la scie.",
            de "Waffe senken und mit Linksklick oder {button} die Plasmasäge schwingen.",
            it "Abbassa l'arma e fai clic con il tasto sinistro o premi {button} per usare la sega.",
            es "Baja el arma y haz clic izquierdo o pulsa {button} para usar la sierra.",
            ja "武器を下げ、左クリックかパッドの{button}でプラズマソーを振ります。",
            ko "무기를 내리고 왼쪽 클릭 또는 패드의 {button}로 플라즈마 톱을 휘두르세요.",
        ),
        ("TUTORIAL_STOMP_TEXT", [_, button]) if independent_combat => line!(lang,
            fr "Arme baissée, faites un clic molette ou appuyez sur {button} pour piétiner.",
            de "Waffe senken und mit Mittelklick oder {button} stampfen.",
            it "Abbassa l'arma e fai clic con il tasto centrale o premi {button} per calpestare.",
            es "Baja el arma y haz clic con el botón central o pulsa {button} para pisotear.",
            ja "武器を下げ、中央クリックかパッドの{button}で踏みつけます。",
            ko "무기를 내리고 가운데 클릭 또는 패드의 {button}로 짓밟으세요.",
        ),
        ("TUTORIAL_MELEE_TEXT", [open, pad_open, hit, pad_hit]) => line!(lang,
            fr "Ouvrez le boîtier électrique avec {open} ou {pad_open} sur la manette. Utilisez ensuite la scie à plasma avec {hit} ou {pad_hit}.",
            de "Den Stromkasten mit {open} oder {pad_open} am Controller öffnen. Dann mit {hit} oder {pad_hit} die Plasmasäge schwingen.",
            it "Apri il quadro elettrico con {open} o {pad_open} sul controller. Usa la sega al plasma con {hit} o {pad_hit}.",
            es "Abre la caja eléctrica con {open} o {pad_open} en el mando. Usa la sierra de plasma con {hit} o {pad_hit}.",
            ja "{open}またはパッドの{pad_open}で電源ボックスを開け、{hit}または{pad_hit}でプラズマソーを振ります。",
            ko "{open} 또는 패드의 {pad_open}로 전력 상자를 열고 {hit} 또는 {pad_hit}로 플라즈마 톱을 휘두르세요.",
        ),
        ("TUTORIAL_PLASMA_SAW_TEXT", [key, button]) => line!(lang,
            fr "Utilisez la scie à plasma avec {key} ou {button} sur la manette.",
            de "Mit {key} oder {button} am Controller die Plasmasäge schwingen.",
            it "Usa la sega al plasma con {key} o {button} sul controller.",
            es "Usa la sierra de plasma con {key} o {button} en el mando.",
            ja "{key}またはパッドの{button}でプラズマソーを振ります。",
            ko "{key} 또는 패드의 {button}로 플라즈마 톱을 휘두르세요.",
        ),
        ("TUTORIAL_STOMP_TEXT", [key, button]) => line!(lang,
            fr "Approchez-vous et écrasez la cible avec {key} ou {button} sur la manette.",
            de "Zum Ziel gehen und mit {key} oder {button} am Controller zustampfen.",
            it "Avvicinati e calpesta il bersaglio con {key} o {button} sul controller.",
            es "Acércate y pisa el objetivo con {key} o {button} en el mando.",
            ja "対象に近づき、{key}またはパッドの{button}で踏みつけます。",
            ko "대상에 다가가 {key} 또는 패드의 {button}로 밟으세요.",
        ),
        ("TUTORIAL_QUICK_TURN_TEXT", [key, button]) => line!(lang,
            fr "Faites demi-tour avec {key} ou {button} sur la manette.",
            de "Mit {key} oder {button} am Controller schnell umdrehen.",
            it "Girati di scatto con {key} o {button} sul controller.",
            es "Date la vuelta con {key} o {button} en el mando.",
            ja "{key}またはパッドの{button}ですばやく振り向きます。",
            ko "{key} 또는 패드의 {button}로 빠르게 뒤돌아보세요.",
        ),
        ("TUTORIAL_LOCATOR_TEXT", [keys @ .., button]) if !keys.is_empty() => {
            let key = keys.join(" / ");
            line!(lang,
                fr "Affichez le chemin et l’objectif actuel avec {key} ou {button} sur la manette.",
                de "Mit {key} oder {button} am Controller den Weg und das aktuelle Ziel anzeigen.",
                it "Visualizza il percorso e l’obiettivo attuale con {key} o {button} sul controller.",
                es "Muestra la ruta y el objetivo actual con {key} o {button} en el mando.",
                ja "{key}またはパッドの{button}でルートと現在の目標を表示します。",
                ko "{key} 또는 패드의 {button}로 경로와 현재 목표를 확인하세요.",
            )
        }
        ("TUTORIAL_BENCH_TEXT", [key, button]) => line!(lang,
            fr "Accédez au banc avec {key} ou {button} sur la manette. Améliorez votre RIG et vos armes avec des points de force.",
            de "Die Werkbank mit {key} oder {button} am Controller öffnen. Mit Energieknoten RIG und Waffen verbessern.",
            it "Apri il banco con {key} o {button} sul controller. Usa i nodi energetici per potenziare RIG e armi.",
            es "Usa el banco con {key} o {button} en el mando. Mejora el DRI y las armas con nodos de energía.",
            ja "{key}またはパッドの{button}でベンチを開き、パワーノードでRIGや武器を強化します。",
            ko "{key} 또는 패드의 {button}로 작업대를 열어 파워 노드로 RIG와 무기를 강화하세요.",
        ),
        ("TUTORIAL_STORE_TEXT", [key, button]) => line!(lang,
            fr "Ouvrez la boutique avec {key} ou {button} sur la manette pour acheter des combinaisons, des munitions et des points de force.",
            de "Den Shop mit {key} oder {button} am Controller öffnen, um Anzüge, Munition und Energieknoten zu kaufen.",
            it "Apri il negozio con {key} o {button} sul controller per acquistare tute, munizioni e nodi energetici.",
            es "Abre la tienda con {key} o {button} en el mando para comprar trajes, munición y nodos de energía.",
            ja "{key}またはパッドの{button}でストアを開き、スーツや弾薬、パワーノードを購入します。",
            ko "{key} 또는 패드의 {button}로 상점을 열어 슈트, 탄약과 파워 노드를 구입하세요.",
        ),
        ("TUTORIAL_WEAPON_SELECT_TEXT", [a, b, c, d, e, _]) => line!(lang,
            fr "{a} Cutter plasma / {b} Découpeur / {c} Trancheur / {d} Forsma / {e} Arme d’assaut lourde.\nCroix : haut, droite, bas, gauche dans cet ordre. Maintenez une direction pour la dernière arme.",
            de "{a} Plasmacutter / {b} Ripper / {c} Strahlenkanone / {d} Entkerner / {e} Schweres Impulsgewehr.\nSteuerkreuz in dieser Reihenfolge: oben, rechts, unten, links. Für die letzte Waffe eine Richtung halten.",
            it "{a} Lama al plasma / {b} Tagliatore / {c} Pistola multiraggio / {d} Estrattore / {e} Fucile a impulsi pesante.\nCroce direzionale in ordine: su, destra, giù, sinistra. Tieni premuto per la quinta arma.",
            es "{a} Cort. de plasma / {b} Sierra trituradora / {c} Cañón lineal / {d} Desnucleador / {e} Rifle de pulso.\nCruceta en orden: arriba, derecha, abajo, izquierda. Mantén una dirección para la quinta arma.",
            ja "{a} プラズマカッター / {b} リッパー / {c} ラインガン / {d} コアラー / {e} ヘビーパルスライフル。\n方向キーは順に上、右、下、左。いずれかを長押しすると5番目の武器を選択します。",
            ko "{a} 플라스마 절단기 / {b} 리퍼 / {c} 라인 건 / {d} 추출기 / {e} 헤비 펄스 라이플.\n방향 패드는 순서대로 위, 오른쪽, 아래, 왼쪽입니다. 아무 방향이나 길게 누르면 다섯 번째 무기를 선택합니다.",
        ),
        ("TUTORIAL_ZERO_G_JUMP_TEXT", [_, _, _, key, _, _]) => line!(lang,
            fr "Visez une surface praticable et appuyez sur Maj+Espace, V ou {key}. Sur la manette, maintenez LT et appuyez sur R3 ou sur le haut de la croix.",
            de "Ziel anvisieren und mit Umschalt+Leertaste, V oder {key} springen. Am Controller LT halten und R3 oder das Steuerkreuz nach oben drücken.",
            it "Mira a una superficie calpestabile e premi Maiusc+Spazio, V o {key}. Sul controller tieni premuto LT e premi R3 o Su sulla croce direzionale.",
            es "Apunta a una superficie transitable y pulsa Mayús+Espacio, V o {key}. En el mando, mantén LT y pulsa R3 o arriba en la cruceta.",
            ja "着地できる面を狙い、Shift+Space、V、{key}のいずれかで無重力ジャンプ。パッドではLTを押しながらR3か十字キーの上を押します。",
            ko "착지할 곳을 조준하고 Shift+Space, V 또는 {key}로 점프하세요. 패드에서는 LT를 누른 채 R3 또는 방향키 위를 누르세요.",
        ),
        _ => return None,
    })
}

// The shipping 1.3.34 Japanese table has empty values. Supply our own
// headings only for the PC cards we translate and only on bank fallback.
pub(super) fn japanese_title(id: &str) -> Option<&'static str> {
    Some(match id {
        "TUTORIAL_MOVE_TITLE" => "移動",
        "TUTORIAL_LOOK_TITLE" => "視点操作",
        "TUTORIAL_AIM_TITLE" => "照準と射撃",
        "TUTORIAL_FIRE_TITLE" => "射撃",
        "TUTORIAL_ALT_FIRE_TITLE" | "TUTORIAL_ALT_FIRE_PC_TITLE" => "射撃モードの切り替え",
        "TUTORIAL_CORER_BEAM_TITLE" => "コアラーのビーム操作",
        "TUTORIAL_CORER_TITLE" => "コアラーの発射",
        "TUTORIAL_REMOTE_SAW_TITLE" => "リモートソーの操作",
        "TUTORIAL_SAW_SHOT_TITLE" => "ブレードの発射",
        "TUTORIAL_KINESIS_TITLE" => "キネシス",
        "TUTORIAL_STASIS_TITLE" => "ステイシス",
        "TUTORIAL_RELOAD_TITLE" => "リロード",
        "TUTORIAL_MELEE_TITLE" => "近接攻撃",
        "TUTORIAL_PLASMA_SAW_TITLE" => "プラズマソー",
        "TUTORIAL_STOMP_TITLE" => "踏みつけ",
        "TUTORIAL_QUICK_TURN_TITLE" => "クイックターン",
        "TUTORIAL_LOCATOR_TITLE" => "ロケーター",
        "TUTORIAL_BENCH_TITLE" => "アップグレードベンチ",
        "TUTORIAL_STORE_TITLE" => "ストア",
        "TUTORIAL_WEAPON_SELECT_TITLE" => "武器の選択",
        "TUTORIAL_ZERO_G_JUMP_TITLE" => "無重力ジャンプ",
        _ => return None,
    })
}
