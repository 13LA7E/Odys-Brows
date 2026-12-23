//! Which language a page is written in (Q-09b), so the right translation model is used. Letters
//! decide for most of the world; languages that share an alphabet are told apart by their most
//! common words. What the page says about itself (`lang`) is often wrong, so it only settles a
//! close call. Codes are those of the translation models.

/// Common short words, chosen to differ between neighbours.
const WORDS: &[(&str, &str)] = &[
    (
        "af",
        "die en van in is het nie om te wat vir met op sy hy was ook hulle deur aan word dié sal",
    ),
    (
        "az",
        "və bu bir üçün ilə də da olan edir ki daha onun sonra o var kimi çox deyil edilib",
    ),
    (
        "bs",
        "je i u na se da za su od sa što koji kao ili biti nije će također godine uslovi sedmice",
    ),
    (
        "ca",
        "el la de i que en és per amb un una els les del no al són més com però aquest també dels",
    ),
    (
        "cs",
        "a se na je že v s z do o jako pro ale by jsou které který bylo není také už podle při",
    ),
    (
        "da",
        "og i at det er en til på af for med den der ikke som et de har kan ud efter blev også af nogle",
    ),
    (
        "de",
        "der die und das ist in den von zu mit nicht ein eine auf für sich dem auch es werden im wird wir bei oder",
    ),
    (
        "en",
        "the of and to in is that for it was on are with as be this by from or have an not you at",
    ),
    (
        "es",
        "el la de que y en los se del las un por con una para es no su al más como lo pero sus son este",
    ),
    (
        "et",
        "ja on ei et see oma ka kui mis aga ning selle või oli kes nii siis ta üks mida pärast",
    ),
    (
        "eu",
        "eta da ez bat dira zen dute ere egin duen du izan baina bere hau beste dituzte dela egiten",
    ),
    (
        "fi",
        "ja on ei että se oli hän mutta ovat myös kuin joka sen niin ole tai mukaan vuoden jos sekä",
    ),
    (
        "fr",
        "le la les de et des en un une du est que qui dans pour pas au sur par plus ce il avec sont ne se",
    ),
    (
        "gl",
        "o a de que e en do da os un unha por con para non é máis como dos das ao pola súa foi tamén",
    ),
    (
        "hr",
        "je i u na se da za su od s što koji kao ili biti nije će također godine uvjeti tjedna tko",
    ),
    (
        "hu",
        "a az és hogy nem is egy van volt meg de ez azt csak el már még mint vagy amely szerint",
    ),
    (
        "id",
        "yang dan di untuk dengan dari ini itu tidak adalah pada akan dalam karena juga oleh bisa saat bahwa",
    ),
    (
        "is",
        "og að er á í sem við til það var um fyrir með ekki en eru hann af því hefur verið",
    ),
    (
        "it",
        "il di che e la in un è per una non sono del con le si da i dei nel alla della gli anche più come",
    ),
    (
        "lt",
        "ir yra tai kad su į iš o bet kaip jis buvo ne už apie tik ar dėl taip pat metų",
    ),
    (
        "lv",
        "un ir ka ar uz no par to kas bet arī kā tika nav pēc vai lai gada šis savu",
    ),
    (
        "ms",
        "yang dan di untuk dengan dari ini itu tidak adalah pada akan dalam kerana juga oleh boleh ialah bahawa",
    ),
    (
        "nb",
        "og i at det er en til på av for med den som ikke et de har kan ut etter ble også fra noen",
    ),
    (
        "nl",
        "de het een van en in is dat op te voor met zijn niet aan er ook om door bij naar uit wordt maar",
    ),
    (
        "pl",
        "i w na z się nie do że jest to o jak za od po co są dla ale przez który tym także być",
    ),
    (
        "pt",
        "o a de que e do da em um uma para com não os as no na por mais como dos se foi ao são também você",
    ),
    (
        "ro",
        "și în de la a cu pe care nu din este un o mai că pentru sunt fi au ce dar prin sau",
    ),
    (
        "sk",
        "a sa na je že v s z do o ako pre ale by sú ktoré ktorý bolo nie aj už podľa pri",
    ),
    (
        "sl",
        "in je v na se da za so ki pa z ne bi tudi po kot od ali ni bil še pri leta",
    ),
    (
        "sq",
        "dhe në të e i për me një që nga është se nuk ka do janë ky më si por",
    ),
    (
        "sr",
        "je i u na se da za su od sa što koji kao ili biti nije će takođe godine uslovi nedelje",
    ),
    (
        "sv",
        "och i att det är en på för av som med den till inte ett de har kan om från var också eller",
    ),
    (
        "tl",
        "ang ng sa na mga at ay ito hindi si para kung nang niya siya may ko mula kanyang",
    ),
    (
        "tr",
        "ve bir bu için ile da de olarak çok daha olan gibi ne kadar sonra var değil en ancak",
    ),
    (
        "vi",
        "và của là có được trong cho không một các với này người đã những khi để từ đến",
    ),
    // Cyrillic
    (
        "be",
        "і ў не на што з да ў як гэта за па ён быў для яго але таксама",
    ),
    (
        "bg",
        "и на да в е се за от не с че по са като това ще бъде или си който",
    ),
    (
        "ru",
        "и в не на что с он по это как из к у за от но его для был же также",
    ),
    (
        "sr",
        "је и у на се да за су од са што који као или бити није ће такође",
    ),
    (
        "uk",
        "і в не на що з до та як це у за від для його але був також є",
    ),
    // Arabic script
    (
        "ar",
        "في من على أن إلى التي عن هذا الذي ما لا كان مع هذه بعد قال أو كل",
    ),
    (
        "fa",
        "و در به از که این را با است برای آن یک می خود تا شد های بر",
    ),
    ("ug", "ۋە بۇ بىر بىلەن ئۇ دەپ ئۈچۈن قىلىش ھەم بولۇپ ئۇيغۇر"),
    (
        "ur",
        "کے کی میں ہے کا اور سے کو نے پر یہ ہیں کہ اس بھی نہیں تھا",
    ),
    // Devanagari
    ("hi", "के है में की और से का को हैं ने यह पर नहीं भी कि एक था"),
    ("mr", "आणि आहे या च्या ते हे व मध्ये आहेत नाही होते केले की त्या"),
];

/// Bosnian, Croatian and Serbian (in Latin letters) can hardly be told apart, nor can Malay and
/// Indonesian or Danish and Norwegian by a short text: the page's own word counts for more there.
const TWINS: &[&[&str]] = &[
    &["bs", "hr", "sr"],
    &["id", "ms"],
    &["da", "nb"],
    &["cs", "sk"],
];

/// `lang` of a page as one of our codes: `de-AT` is `de`, `zh-TW` is `zh-Hant`.
pub fn code(lang: &str) -> Option<String> {
    let lang = lang.trim().to_ascii_lowercase().replace('_', "-");
    let mut parts = lang.split('-');
    let main = parts.next().filter(|m| (2..=3).contains(&m.len()))?;
    if main == "zh" {
        let hant = parts.any(|p| matches!(p, "hant" | "tw" | "hk" | "mo"));
        return Some(if hant { "zh-Hant" } else { "zh-Hans" }.into());
    }
    Some(
        match main {
            "no" | "nn" => "nb",
            "iw" => "he",
            "in" => "id",
            "fil" => "tl",
            "sh" => "hr",
            other => other,
        }
        .into(),
    )
}

/// The language that this script alone decides, or the script for the word lists.
fn script(c: char) -> &'static str {
    match c as u32 {
        0x3040..=0x30FF => "ja",
        0xAC00..=0xD7AF | 0x1100..=0x11FF => "ko",
        0x4E00..=0x9FFF | 0x3400..=0x4DBF => "han",
        0x0E00..=0x0E7F => "th",
        0x0370..=0x03FF | 0x1F00..=0x1FFF => "el",
        0x0590..=0x05FF => "he",
        0x0980..=0x09FF => "bn",
        0x0A80..=0x0AFF => "gu",
        0x0B80..=0x0BFF => "ta",
        0x0C00..=0x0C7F => "te",
        0x0C80..=0x0CFF => "kn",
        0x0D00..=0x0D7F => "ml",
        0x0400..=0x04FF | 0x0600..=0x06FF | 0x0900..=0x097F => "words",
        _ if c.is_alphabetic() => "words",
        _ => "",
    }
}

const SIMPLIFIED: &str = "们这个来时会为对国说过还发后里没开见长问动现实经话东车马鸟电门书";
const TRADITIONAL: &str = "們這個來時會為對國說過還發後裡沒開見長問動現實經話東車馬鳥電門書";

/// The language of `text`; `lang` is what the page says. `None`: too little to tell, and the page
/// does not say.
pub fn detect(text: &str, lang: &str) -> Option<String> {
    let said = code(lang);
    let mut scripts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for c in text.chars() {
        *scripts.entry(script(c)).or_default() += 1;
    }
    scripts.remove("");
    let letters: usize = scripts.values().sum();
    if letters == 0 {
        return said;
    }
    let share = |name: &str| *scripts.get(name).unwrap_or(&0) as f64 / letters as f64;
    // Japanese mixes in Chinese characters, never the other way round.
    if share("ja") > 0.08 && share("ja") + share("han") > 0.3 {
        return Some("ja".into());
    }
    if share("han") > 0.4 {
        let count = |set: &str| text.chars().filter(|c| set.contains(*c)).count();
        let (s, t) = (count(SIMPLIFIED), count(TRADITIONAL));
        return Some(match s.cmp(&t) {
            std::cmp::Ordering::Greater => "zh-Hans".into(),
            std::cmp::Ordering::Less => "zh-Hant".into(),
            std::cmp::Ordering::Equal => said
                .filter(|s| s.starts_with("zh"))
                .unwrap_or("zh-Hans".into()),
        });
    }
    if let Some((name, n)) = scripts.iter().max_by_key(|(_, n)| **n)
        && *name != "words"
        && *name != "han"
        && *n as f64 / letters as f64 > 0.4
    {
        return Some((*name).into());
    }

    let words: Vec<String> = text
        .split(|c: char| {
            !c.is_alphabetic()
                && !('\u{0300}'..='\u{036f}').contains(&c)
                && !('\u{0900}'..='\u{097f}').contains(&c)
        })
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut scores: Vec<(&str, f64)> = Vec::new();
    for (name, list) in WORDS {
        let list: std::collections::HashSet<&str> = list.split(' ').collect();
        let hits = words.iter().filter(|w| list.contains(w.as_str())).count();
        // Lists of different length: a longer one hits more by itself.
        let score = hits as f64 / (list.len() as f64).sqrt();
        match scores.iter_mut().find(|(n, _)| n == name) {
            Some((_, s)) => *s = s.max(score),
            None => scores.push((name, score)),
        }
    }
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (best, top) = scores[0];
    if let Some(said) = &said
        && let Some((_, own)) = scores.iter().find(|(n, _)| n == said)
    {
        let twins = TWINS
            .iter()
            .any(|t| t.contains(&best) && t.contains(&said.as_str()));
        if *own >= top * if twins { 0.5 } else { 0.85 } {
            return Some(said.clone());
        }
    }
    // Enough common words to be sure, in a text long enough to have some.
    if top * 4.8 >= 3.0 && top * 4.8 >= words.len() as f64 * 0.08 {
        return Some(best.into());
    }
    said.or((top > 0.0).then(|| best.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_told_apart_whatever_the_page_says() {
        for (want, text) in [
            (
                "de",
                "Der Zug nach München hat heute zwei Stunden Verspätung, und die Bahn weiß nicht, wann es weitergeht.",
            ),
            (
                "nl",
                "De trein naar Utrecht heeft vandaag twee uur vertraging en het is niet duidelijk wanneer er weer een rijdt.",
            ),
            (
                "af",
                "Die trein het vandag twee uur vertraging en dit is nie duidelik wanneer hy weer sal ry nie, sê hulle.",
            ),
            (
                "fr",
                "Le train pour Lyon a deux heures de retard et la compagnie ne sait pas quand il va partir.",
            ),
            (
                "es",
                "El tren a Madrid lleva dos horas de retraso y la compañía no sabe cuándo va a salir, según los viajeros.",
            ),
            (
                "pt",
                "O trem para São Paulo está com duas horas de atraso e a empresa não sabe quando ele vai sair.",
            ),
            (
                "gl",
                "O tren a Vigo leva dúas horas de atraso e a compañía non sabe cando vai saír, din os viaxeiros da súa estación.",
            ),
            (
                "ca",
                "El tren de Girona porta dues hores de retard i la companyia no sap quan sortirà, segons els viatgers.",
            ),
            (
                "it",
                "Il treno per Milano ha due ore di ritardo e la compagnia non sa quando partirà, dicono i viaggiatori.",
            ),
            (
                "ro",
                "Trenul de Cluj are o întârziere de două ore și compania nu știe când va pleca, spun călătorii care sunt în gară.",
            ),
            (
                "pl",
                "Pociąg do Krakowa ma dwie godziny opóźnienia i nie wiadomo, kiedy odjedzie, bo jest awaria na torach.",
            ),
            (
                "cs",
                "Vlak do Brna má dvě hodiny zpoždění a není jasné, kdy pojede, protože je porucha na trati, která se opravuje.",
            ),
            (
                "sk",
                "Vlak do Košíc má dve hodiny meškanie a nie je jasné, kedy pôjde, pretože je porucha na trati, ktorá sa opravuje.",
            ),
            (
                "sl",
                "Vlak v Maribor ima dve uri zamude in ni jasno, kdaj bo odpeljal, ker je na progi okvara, ki se odpravlja.",
            ),
            (
                "sv",
                "Tåget till Malmö är två timmar försenat och det är inte klart när det går, eftersom det är ett fel på spåret.",
            ),
            (
                "da",
                "Toget til Aarhus er to timer forsinket, og det er ikke klart, hvornår det kører, siger nogle af de rejsende efter mødet.",
            ),
            (
                "fi",
                "Juna Turkuun on kaksi tuntia myöhässä, eikä ole selvää, milloin se lähtee, sillä rata on rikki ja se korjataan.",
            ),
            (
                "et",
                "Rong Tartusse hilineb kaks tundi ja ei ole selge, millal see väljub, sest rada on rikki ning seda parandatakse.",
            ),
            (
                "hu",
                "A vonat két órát késik, és nem tudni, hogy mikor indul, mert egy hiba van a pályán, amelyet most javítanak.",
            ),
            (
                "tr",
                "Ankara treni iki saat gecikti ve ne zaman kalkacağı belli değil, çünkü hatta bir arıza var ve bu onarılıyor.",
            ),
            (
                "vi",
                "Chuyến tàu đến Huế bị trễ hai giờ và không rõ khi nào sẽ chạy, vì đường ray có một sự cố đang được sửa.",
            ),
            (
                "id",
                "Kereta ke Bandung terlambat dua jam dan tidak jelas kapan akan berangkat karena ada kerusakan yang sedang diperbaiki.",
            ),
            (
                "en",
                "The train to Leeds is two hours late and it is not clear when it will leave, because of a fault on the line.",
            ),
            (
                "lt",
                "Traukinys į Kauną vėluoja dvi valandas ir neaišku, kada jis išvyks, nes yra gedimas, kad ir nedidelis.",
            ),
            (
                "lv",
                "Vilciens uz Liepāju kavējas divas stundas un nav skaidrs, kad tas aizies, jo ir bojājums, ko arī labo.",
            ),
            (
                "sq",
                "Treni për në Durrës është me dy orë vonesë dhe nuk dihet se kur do të niset, sepse ka një defekt në linjë.",
            ),
            (
                "ru",
                "Поезд в Казань опаздывает на два часа, и не ясно, когда он отправится, потому что на линии авария.",
            ),
            (
                "uk",
                "Поїзд до Львова запізнюється на дві години, і не ясно, коли він вирушить, бо на лінії аварія, що триває.",
            ),
            (
                "bg",
                "Влакът за Варна закъснява с два часа и не е ясно кога ще тръгне, защото има повреда, която се отстранява.",
            ),
            (
                "ar",
                "القطار إلى الإسكندرية متأخر ساعتين ولا أحد يعرف متى سيغادر، بسبب عطل في الخط الذي يجري إصلاحه.",
            ),
            (
                "fa",
                "قطار شیراز دو ساعت تأخیر دارد و معلوم نیست که کی حرکت می کند، چون در خط یک خرابی است.",
            ),
            (
                "ur",
                "لاہور کی ٹرین دو گھنٹے لیٹ ہے اور یہ معلوم نہیں کہ کب چلے گی کیونکہ لائن میں خرابی ہے۔",
            ),
            (
                "hi",
                "मुंबई की ट्रेन दो घंटे देर से है और यह साफ नहीं है कि वह कब चलेगी।",
            ),
            (
                "mr",
                "पुण्याची गाडी दोन तास उशिरा आहे आणि ती कधी सुटेल हे स्पष्ट नाही.",
            ),
            ("el", "Το τρένο για Θεσσαλονίκη έχει δύο ώρες καθυστέρηση."),
            ("he", "הרכבת לחיפה מאחרת בשעתיים."),
            (
                "ja",
                "新幹線は2時間遅れています。いつ出発するかわかりません。",
            ),
            ("ko", "부산행 열차가 두 시간 늦고 있습니다."),
            (
                "zh-Hans",
                "开往上海的列车晚点两个小时，还不知道什么时候发车。",
            ),
            (
                "zh-Hant",
                "開往高雄的列車晚點兩個小時，還不知道什麼時候發車。",
            ),
            ("th", "รถไฟไปเชียงใหม่ล่าช้าสองชั่วโมง"),
        ] {
            assert_eq!(detect(text, "").as_deref(), Some(want), "{text}");
            // Many sites leave "en" from their template.
            assert_eq!(detect(text, "en").as_deref(), Some(want), "lang=en: {text}");
        }
    }

    #[test]
    fn the_page_settles_a_close_call() {
        let twins = "Vlak kasni dva sata i nije jasno kada će krenuti, jer je kvar na pruzi koji se popravlja.";
        for lang in ["hr", "bs-BA", "sr-Latn"] {
            assert_eq!(detect(twins, lang), code(lang));
        }
        assert_eq!(detect("Warenkorb", "de-AT").as_deref(), Some("de"));
        assert_eq!(detect("1234 €", ""), None);
        assert_eq!(code("zh-TW").as_deref(), Some("zh-Hant"));
        assert_eq!(code("zh_CN").as_deref(), Some("zh-Hans"));
        assert_eq!(code("no").as_deref(), Some("nb"));
        assert_eq!(code("x"), None);
    }
}
