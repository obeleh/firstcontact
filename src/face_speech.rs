//! Callout lip sync without audio: English text to visemes by letter rules,
//! and visemes to ARKit mouth weights, for `skin::face`.
//!
//! Ported from TalkingHead by Mika Suominen (MIT, github.com/met4citizen/
//! TalkingHead at d23161e): the letter rules, `wordsToVisemes` and
//! `visemeDurations` of `modules/lipsync-en.mjs` (themselves adapted from
//! NRL Report 7948, 1976), the ramp of `speakText` in
//! `modules/talkinghead.mjs`, and the viseme to ARKit table of
//! `blender/build-visemes-from-arkit.py`. Copyright (c) 2023-2024
//! Mika Suominen; the MIT notice is in `assets-src/talkinghead/LICENSE`.

/// The Oculus visemes TalkingHead speaks in, and its ARKit mix for each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Viseme {
    Sil,
    PP,
    FF,
    TH,
    DD,
    KK,
    CH,
    SS,
    NN,
    RR,
    AA,
    E,
    I,
    O,
    U,
}

impl Viseme {
    fn parse(name: &str) -> Self {
        match name {
            "PP" => Self::PP,
            "FF" => Self::FF,
            "TH" => Self::TH,
            "DD" => Self::DD,
            "kk" => Self::KK,
            "CH" => Self::CH,
            "SS" => Self::SS,
            "nn" => Self::NN,
            "RR" => Self::RR,
            "aa" => Self::AA,
            "E" => Self::E,
            "I" => Self::I,
            "O" => Self::O,
            "U" => Self::U,
            // The rules also name `OO` and `EE`, which TalkingHead has no
            // shape for: a beat with the mouth at rest.
            _ => Self::Sil,
        }
    }

    /// Relative length, 1 being average (`visemeDurations`).
    fn duration(self) -> f32 {
        match self {
            Self::AA => 0.95,
            Self::E => 0.90,
            Self::I => 0.92,
            Self::O => 0.96,
            Self::U => 0.95,
            Self::PP => 1.08,
            Self::SS => 1.23,
            Self::DD => 1.05,
            Self::KK => 1.21,
            Self::NN | Self::RR => 0.88,
            Self::TH | Self::FF | Self::CH | Self::Sil => 1.,
        }
    }

    /// How hard it is pressed: the lip closures harder than the rest.
    fn strength(self) -> f32 {
        if matches!(self, Self::PP | Self::FF) {
            0.9
        } else {
            0.6
        }
    }

    /// Its ARKit shapes at full strength.
    pub(super) fn mix(self) -> &'static [(&'static str, f32)] {
        match self {
            Self::Sil => &[],
            Self::AA => &[("jawOpen", 0.6)],
            Self::E => &[
                ("mouthPressLeft", 0.8),
                ("mouthPressRight", 0.8),
                ("mouthDimpleLeft", 1.0),
                ("mouthDimpleRight", 1.0),
                ("jawOpen", 0.3),
            ],
            Self::I => &[
                ("mouthPressLeft", 0.6),
                ("mouthPressRight", 0.6),
                ("mouthDimpleLeft", 0.6),
                ("mouthDimpleRight", 0.6),
                ("jawOpen", 0.2),
            ],
            Self::O => &[("mouthPucker", 1.0), ("jawForward", 0.6), ("jawOpen", 0.2)],
            Self::U => &[("mouthFunnel", 1.0)],
            Self::PP => &[
                ("mouthRollLower", 0.8),
                ("mouthRollUpper", 0.8),
                ("mouthUpperUpLeft", 0.3),
                ("mouthUpperUpRight", 0.3),
            ],
            Self::FF => &[
                ("mouthPucker", 1.0),
                ("mouthShrugUpper", 1.0),
                ("mouthLowerDownLeft", 0.2),
                ("mouthLowerDownRight", 0.2),
                ("mouthDimpleLeft", 1.0),
                ("mouthDimpleRight", 1.0),
                ("mouthRollLower", 1.0),
            ],
            Self::DD => &[
                ("mouthPressLeft", 0.8),
                ("mouthPressRight", 0.8),
                ("mouthFunnel", 0.5),
                ("jawOpen", 0.2),
            ],
            Self::SS => &[
                ("mouthPressLeft", 0.8),
                ("mouthPressRight", 0.8),
                ("mouthLowerDownLeft", 0.5),
                ("mouthLowerDownRight", 0.5),
                ("jawOpen", 0.1),
            ],
            Self::TH => &[
                ("mouthRollUpper", 0.6),
                ("jawOpen", 0.2),
                ("tongueOut", 0.4),
            ],
            Self::CH | Self::RR => &[("mouthPucker", 0.5), ("jawOpen", 0.2)],
            Self::KK => &[
                ("mouthLowerDownLeft", 0.4),
                ("mouthLowerDownRight", 0.4),
                ("mouthDimpleLeft", 0.3),
                ("mouthDimpleRight", 0.3),
                ("mouthFunnel", 0.3),
                ("mouthPucker", 0.3),
                ("jawOpen", 0.15),
            ],
            Self::NN => &[
                ("mouthLowerDownLeft", 0.4),
                ("mouthLowerDownRight", 0.4),
                ("mouthDimpleLeft", 0.3),
                ("mouthDimpleRight", 0.3),
                ("mouthFunnel", 0.3),
                ("mouthPucker", 0.3),
                ("jawOpen", 0.15),
                ("tongueOut", 0.2),
            ],
        }
    }
}

/// Letter rules: `left[LETTERS]right=visemes`, tried in order for the
/// letter at hand; the first whose context matches wins.
const RULES: &[(char, &[&str])] = &[
    (
        'A',
        &[
            "[A] =aa",
            " [ARE] =aa RR",
            " [AR]O=aa RR",
            "[AR]#=E RR",
            " ^[AS]#=E SS",
            "[A]WA=aa",
            "[AW]=aa",
            " :[ANY]=E nn I",
            "[A]^+#=E",
            "#:[ALLY]=aa nn I",
            " [AL]#=aa nn",
            "[AGAIN]=aa kk E nn",
            "#:[AG]E=I kk",
            "[A]^+:#=aa",
            ":[A]^+ =E",
            "[A]^%=E",
            " [ARR]=aa RR",
            "[ARR]=aa RR",
            " :[AR] =aa RR",
            "[AR] =E",
            "[AR]=aa RR",
            "[AIR]=E RR",
            "[AI]=E",
            "[AY]=E",
            "[AU]=aa",
            "#:[AL] =aa nn",
            "#:[ALS] =aa nn SS",
            "[ALK]=aa kk",
            "[AL]^=aa nn",
            " :[ABLE]=E PP aa nn",
            "[ABLE]=aa PP aa nn",
            "[ANG]+=E nn kk",
            "[A]=aa",
        ],
    ),
    (
        'B',
        &[
            " [BE]^#=PP I",
            "[BEING]=PP I I nn",
            " [BOTH] =PP O TH",
            " [BUS]#=PP I SS",
            "[BUIL]=PP I nn",
            "[B]=PP",
        ],
    ),
    (
        'C',
        &[
            " [CH]^=kk",
            "^E[CH]=kk",
            "[CH]=CH",
            " S[CI]#=SS aa",
            "[CI]A=SS",
            "[CI]O=SS",
            "[CI]EN=SS",
            "[C]+=SS",
            "[CK]=kk",
            "[COM]%=kk aa PP",
            "[C]=kk",
        ],
    ),
    (
        'D',
        &[
            "#:[DED] =DD I DD",
            ".E[D] =DD",
            "#^:E[D] =DD",
            " [DE]^#=DD I",
            " [DO] =DD U",
            " [DOES]=DD aa SS",
            " [DOING]=DD U I nn",
            " [DOW]=DD aa",
            "[DU]A=kk U",
            "[D]=DD",
        ],
    ),
    (
        'E',
        &[
            "#:[E] =",
            "'^:[E] =",
            " :[E] =I",
            "#[ED] =DD",
            "#:[E]D =",
            "[EV]ER=E FF",
            "[E]^%=I",
            "[ERI]#=I RR I",
            "[ERI]=E RR I",
            "#:[ER]#=E",
            "[ER]#=E RR",
            "[ER]=E",
            " [EVEN]=I FF E nn",
            "#:[E]W=",
            "@[EW]=U",
            "[EW]=I U",
            "[E]O=I",
            "#:&[ES] =I SS",
            "#:[E]S =",
            "#:[ELY] =nn I",
            "#:[EMENT]=PP E nn DD",
            "[EFUL]=FF U nn",
            "[EE]=I",
            "[EARN]=E nn",
            " [EAR]^=E",
            "[EAD]=E DD",
            "#:[EA] =I aa",
            "[EA]SU=E",
            "[EA]=I",
            "[EIGH]=E",
            "[EI]=I",
            " [EYE]=aa",
            "[EY]=I",
            "[EU]=I U",
            "[E]=E",
        ],
    ),
    ('F', &["[FUL]=FF U nn", "[F]=FF"]),
    (
        'G',
        &[
            "[GIV]=kk I FF",
            " [G]I^=kk",
            "[GE]T=kk E",
            "SU[GGES]=kk kk E SS",
            "[GG]=kk",
            " B#[G]=kk",
            "[G]+=kk",
            "[GREAT]=kk RR E DD",
            "#[GH]=",
            "[G]=kk",
        ],
    ),
    (
        'H',
        &[
            " [HAV]=I aa FF",
            " [HERE]=I I RR",
            " [HOUR]=aa EE",
            "[HOW]=I aa",
            "[H]#=I",
            "[H]=",
        ],
    ),
    (
        'I',
        &[
            " [IN]=I nn",
            " [I] =aa",
            "[IN]D=aa nn",
            "[IER]=I E",
            "#:R[IED] =I DD",
            "[IED] =aa DD",
            "[IEN]=I E nn",
            "[IE]T=aa E",
            " :[I]%=aa",
            "[I]%=I",
            "[IE]=I",
            "[I]^+:#=I",
            "[IR]#=aa RR",
            "[IZ]%=aa SS",
            "[IS]%=aa SS",
            "[I]D%=aa",
            "+^[I]^+=I",
            "[I]T%=aa",
            "#^:[I]^+=I",
            "[I]^+=aa",
            "[IR]=E",
            "[IGH]=aa",
            "[ILD]=aa nn DD",
            "[IGN] =aa nn",
            "[IGN]^=aa nn",
            "[IGN]%=aa nn",
            "[IQUE]=I kk",
            "[I]=I",
        ],
    ),
    ('J', &["[J]=kk"]),
    ('K', &[" [K]N=", "[K]=kk"]),
    (
        'L',
        &[
            "[LO]C#=nn O",
            "L[L]=",
            "#^:[L]%=aa nn",
            "[LEAD]=nn I DD",
            "[L]=nn",
        ],
    ),
    ('M', &["[MOV]=PP U FF", "[M]=PP"]),
    (
        'N',
        &[
            "E[NG]+=nn kk",
            "[NG]R=nn kk",
            "[NG]#=nn kk",
            "[NGL]%=nn kk aa nn",
            "[NG]=nn",
            "[NK]=nn kk",
            " [NOW] =nn aa",
            "[N]=nn",
        ],
    ),
    (
        'O',
        &[
            "[OF] =aa FF",
            "[OROUGH]=E O",
            "#:[OR] =E",
            "#:[ORS] =E SS",
            "[OR]=aa RR",
            " [ONE]=FF aa nn",
            "[OW]=O",
            " [OVER]=O FF E",
            "[OV]=aa FF",
            "[O]^%=O",
            "[O]^EN=O",
            "[O]^I#=O",
            "[OL]D=O nn",
            "[OUGHT]=aa DD",
            "[OUGH]=aa FF",
            " [OU]=aa",
            "H[OU]S#=aa",
            "[OUS]=aa SS",
            "[OUR]=aa RR",
            "[OULD]=U DD",
            "^[OU]^L=aa",
            "[OUP]=U OO",
            "[OU]=aa",
            "[OY]=O",
            "[OING]=O I nn",
            "[OI]=O",
            "[OOR]=aa RR",
            "[OOK]=U kk",
            "[OOD]=U DD",
            "[OO]=U",
            "[O]E=O",
            "[O] =O",
            "[OA]=O",
            " [ONLY]=O nn nn I",
            " [ONCE]=FF aa nn SS",
            "[ON'T]=O nn DD",
            "C[O]N=aa",
            "[O]NG=aa",
            " ^:[O]N=aa",
            "I[ON]=aa nn",
            "#:[ON] =aa nn",
            "#^[ON]=aa nn",
            "[O]ST =O",
            "[OF]^=aa FF",
            "[OTHER]=aa TH E",
            "[OSS] =aa SS",
            "#^:[OM]=aa PP",
            "[O]=aa",
        ],
    ),
    (
        'P',
        &[
            "[PH]=FF",
            "[PEOP]=PP I PP",
            "[POW]=PP aa",
            "[PUT] =PP U DD",
            "[P]=PP",
        ],
    ),
    ('Q', &["[QUAR]=kk FF aa RR", "[QU]=kk FF", "[Q]=kk"]),
    ('R', &[" [RE]^#=RR I", "[R]=RR"]),
    (
        'S',
        &[
            "[SH]=SS",
            "#[SION]=SS aa nn",
            "[SOME]=SS aa PP",
            "#[SUR]#=SS E",
            "[SUR]#=SS E",
            "#[SU]#=SS U",
            "#[SSU]#=SS U",
            "#[SED] =SS DD",
            "#[S]#=SS",
            "[SAID]=SS E DD",
            "^[SION]=SS aa nn",
            "[S]S=",
            ".[S] =SS",
            "#:.E[S] =SS",
            "#^:##[S] =SS",
            "#^:#[S] =SS",
            "U[S] =SS",
            " :#[S] =SS",
            " [SCH]=SS kk",
            "[S]C+=",
            "#[SM]=SS PP",
            "#[SN]'=SS aa nn",
            "[S]=SS",
        ],
    ),
    (
        'T',
        &[
            " [THE] =TH aa",
            "[TO] =DD U",
            "[THAT] =TH aa DD",
            " [THIS] =TH I SS",
            " [THEY]=TH E",
            " [THERE]=TH E RR",
            "[THER]=TH E",
            "[THEIR]=TH E RR",
            " [THAN] =TH aa nn",
            " [THEM] =TH E PP",
            "[THESE] =TH I SS",
            " [THEN]=TH E nn",
            "[THROUGH]=TH RR U",
            "[THOSE]=TH O SS",
            "[THOUGH] =TH O",
            " [THUS]=TH aa SS",
            "[TH]=TH",
            "#:[TED] =DD I DD",
            "S[TI]#N=CH",
            "[TI]O=SS",
            "[TI]A=SS",
            "[TIEN]=SS aa nn",
            "[TUR]#=CH E",
            "[TU]A=CH U",
            " [TWO]=DD U",
            "[T]=DD",
        ],
    ),
    (
        'U',
        &[
            " [UN]I=I U nn",
            " [UN]=aa nn",
            " [UPON]=aa PP aa nn",
            "@[UR]#=U RR",
            "[UR]#=I U RR",
            "[UR]=E",
            "[U]^ =aa",
            "[U]^^=aa",
            "[UY]=aa",
            " G[U]#=",
            "G[U]%=",
            "G[U]#=FF",
            "#N[U]=I U",
            "@[U]=I",
            "[U]=I U",
        ],
    ),
    ('V', &["[VIEW]=FF I U", "[V]=FF"]),
    (
        'W',
        &[
            " [WERE]=FF E",
            "[WA]S=FF aa",
            "[WA]T=FF aa",
            "[WHERE]=FF E RR",
            "[WHAT]=FF aa DD",
            "[WHOL]=I O nn",
            "[WHO]=I U",
            "[WH]=FF",
            "[WAR]=FF aa RR",
            "[WOR]^=FF E",
            "[WR]=RR",
            "[W]=FF",
        ],
    ),
    ('X', &[" [X]=SS", "[X]=kk SS"]),
    (
        'Y',
        &[
            "[YOUNG]=I aa nn",
            " [YOU]=I U",
            " [YES]=I E SS",
            " [Y]=I",
            "#^:[Y] =I",
            "#^:[Y]I=I",
            " :[Y] =aa",
            " :[Y]#=aa",
            " :[Y]^+:#=I",
            " :[Y]^#=I",
            "[Y]=I",
        ],
    ),
    ('Z', &["[Z]=SS"]),
];

/// One item of a rule's context.
#[derive(Clone, Copy, Debug)]
enum Token {
    Letter(u8),
    /// One letter of the set.
    One(&'static [u8]),
    /// One or more of the set.
    Some(&'static [u8]),
    /// Zero or more of the set.
    Any(&'static [u8]),
    /// One of the strings.
    Either(&'static [&'static [u8]]),
    /// The start or end of a word.
    Edge,
}

const VOWELS: &[u8] = b"AEIOUY";
const CONSONANTS: &[u8] = b"BCDFGHJKLMNPQRSTVWXZ";

fn token(c: u8) -> Token {
    match c {
        b'#' => Token::Some(VOWELS),
        b'.' => Token::One(b"BDVGJLMNRWZ"),
        b'%' => Token::Either(&[b"ER", b"E", b"ES", b"ED", b"ING", b"ELY"]),
        b'&' => Token::Either(&[b"S", b"C", b"G", b"Z", b"X", b"J", b"CH", b"SH"]),
        b'@' => Token::Either(&[
            b"T", b"S", b"R", b"D", b"L", b"Z", b"N", b"J", b"TH", b"CH", b"SH",
        ]),
        b'^' => Token::One(CONSONANTS),
        b'+' => Token::One(b"EIY"),
        b':' => Token::Any(CONSONANTS),
        b' ' => Token::Edge,
        c => Token::Letter(c),
    }
}

struct Rule {
    left: Vec<Token>,
    letters: &'static [u8],
    right: Vec<Token>,
    visemes: Vec<Viseme>,
}

fn rules(letter: u8) -> &'static [Rule] {
    static PARSED: std::sync::OnceLock<Vec<(u8, Vec<Rule>)>> = std::sync::OnceLock::new();
    let parsed = PARSED.get_or_init(|| {
        RULES
            .iter()
            .map(|(c, rules)| {
                let rules = rules
                    .iter()
                    .map(|rule| {
                        let (pattern, visemes) = rule.split_once('=').unwrap();
                        let (left, rest) = pattern.split_once('[').unwrap();
                        let (letters, right) = rest.split_once(']').unwrap();
                        Rule {
                            left: left.bytes().map(token).collect(),
                            letters: letters.as_bytes(),
                            right: right.bytes().map(token).collect(),
                            visemes: visemes.split_whitespace().map(Viseme::parse).collect(),
                        }
                    })
                    .collect();
                (*c as u8, rules)
            })
            .collect()
    });
    parsed
        .iter()
        .find(|(c, _)| *c == letter)
        .map_or(&[], |(_, r)| r.as_slice())
}

fn word_char(s: &[u8], at: usize) -> bool {
    s.get(at)
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

/// Whether `tokens` match `s` from `at`, ending exactly at `end` if given.
fn matches(tokens: &[Token], s: &[u8], at: usize, end: Option<usize>) -> bool {
    let Some((first, rest)) = tokens.split_first() else {
        return end.is_none_or(|e| e == at);
    };
    let has = |set: &[u8], i: usize| s.get(i).is_some_and(|c| set.contains(c));
    match *first {
        Token::Letter(c) => s.get(at) == Some(&c) && matches(rest, s, at + 1, end),
        Token::One(set) => has(set, at) && matches(rest, s, at + 1, end),
        Token::Some(set) | Token::Any(set) => {
            let least = usize::from(matches!(first, Token::Some(_)));
            let mut n = 0;
            while has(set, at + n) {
                n += 1;
            }
            (least..=n).rev().any(|k| matches(rest, s, at + k, end))
        }
        Token::Either(options) => options
            .iter()
            .any(|o| s[at.min(s.len())..].starts_with(o) && matches(rest, s, at + o.len(), end)),
        Token::Edge => {
            let before = at > 0 && word_char(s, at - 1);
            before != word_char(s, at) && matches(rest, s, at, end)
        }
    }
}

/// A line's visemes, each with its start and length in relative units
/// (`wordsToVisemes`): a repeated viseme lengthens the last one.
pub(super) fn visemes(text: &str) -> Vec<(Viseme, f32, f32)> {
    let s: Vec<u8> = text
        .to_ascii_uppercase()
        .bytes()
        .filter(|c| c.is_ascii())
        .collect();
    let mut out: Vec<(Viseme, f32, f32)> = Vec::new();
    let mut t = 0.;
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        let found = rules(c).iter().find(|r| {
            s[i..].starts_with(r.letters)
                && (0..=i).any(|start| matches(&r.left, &s, start, Some(i)))
                && matches(&r.right, &s, i + r.letters.len(), None)
        });
        let Some(rule) = found else {
            t += match c {
                b' ' => 1.,
                b',' => 3.,
                b'-' | b'\'' => 0.5,
                _ => 0.,
            };
            i += 1;
            continue;
        };
        for &v in &rule.visemes {
            match out.last_mut() {
                Some(last) if last.0 == v => {
                    let d = 0.7 * v.duration();
                    last.2 += d;
                    t += d;
                }
                _ => {
                    out.push((v, t, v.duration()));
                    t += v.duration();
                }
            }
        }
        i += rule.letters.len().max(1);
    }
    out
}

/// How strongly each viseme shows `t` units into the line: it rises from
/// 0.6 units before its start to full 0.5 units after, and falls to nothing
/// 0.5 units after its end (`speakText`).
pub(super) fn weights(
    line: &[(Viseme, f32, f32)],
    t: f32,
) -> impl Iterator<Item = (Viseme, f32)> + '_ {
    line.iter().filter_map(move |&(v, start, length)| {
        let (rise, peak, end) = (start - 0.6, start + 0.5, start + length + 0.5);
        let w = if t <= rise || t >= end {
            return None;
        } else if t < peak {
            (t - rise) / (peak - rise)
        } else {
            (end - t) / (end - peak)
        };
        Some((v, w * v.strength()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Viseme::*;

    fn names(text: &str) -> Vec<Viseme> {
        visemes(text).into_iter().map(|v| v.0).collect()
    }

    #[test]
    fn callouts_read_as_talkinghead_reads_them() {
        // `LipsyncEn.wordsToVisemes` at d23161e, run in node.
        let cases: [(&str, &[Viseme], &[f32]); 4] = [
            (
                "Contact front",
                &[KK, AA, NN, DD, AA, KK, DD, FF, RR, AA, NN, DD],
                &[
                    0., 1.21, 2.16, 3.04, 4.09, 5.04, 6.25, 8.3, 9.3, 10.18, 11.13, 12.01,
                ],
            ),
            (
                "Reloading, cover me",
                &[RR, I, NN, O, DD, I, NN, KK, AA, FF, E, PP, I],
                &[
                    0., 0.88, 1.8, 2.68, 3.64, 4.69, 5.61, 10.49, 11.7, 12.65, 13.65, 15.55, 16.63,
                ],
            ),
            (
                "Grenade out",
                &[KK, RR, E, NN, E, DD, AA, DD],
                &[0., 1.21, 2.09, 2.99, 3.87, 4.77, 6.82, 7.77],
            ),
            (
                "cease fire",
                &[SS, I, SS, FF, AA, RR],
                &[0., 1.23, 2.15, 4.38, 5.38, 6.33],
            ),
        ];
        for (text, want, times) in cases {
            let got = visemes(text);
            assert_eq!(names(text), want, "{text}");
            for ((_, t, _), want) in got.iter().zip(times) {
                assert!((t - want).abs() < 0.001, "{text}: {t} against {want}");
            }
        }
        // The `T` ending "left" and the one starting "two" merge into one
        // longer `DD` across the pause.
        let enemy = visemes("Enemy left, two hundred");
        assert!((enemy[8].2 - 1.785).abs() < 0.001, "{:?}", enemy[8]);
    }

    #[test]
    fn a_viseme_rises_before_its_slot_and_falls_after() {
        let line = visemes("go");
        assert_eq!(names("go"), [KK, O]);
        let at = |t: f32| weights(&line, t).collect::<Vec<_>>();
        assert!(at(-0.7).is_empty());
        let (v, w) = at(0.5)[0];
        assert_eq!(v, KK);
        assert!((w - 0.6).abs() < 1e-6);
        let end = line[1].1 + line[1].2 + 0.5;
        assert!(at(end).is_empty());
    }
}
