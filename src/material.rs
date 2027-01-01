//! The physical material of every surface a round can strike. One value
//! answers how far the round passes through, which mark it leaves, what it
//! throws off and how it sounds, so cover behaves the way it looks.
//!
//! A material has a base, which decides the resistance, and a finish on the
//! struck face. Paint changes only the visible scratch. A facing such as the
//! Range backstop's planks over an earth berm changes the face that is hit,
//! but not the strength of the cover behind it.

/// What a solid is made of. It decides how deep a round passes through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Base {
    Glass,
    Wood,
    #[default]
    Masonry,
    Steel,
    Earth,
    Turf,
    Gravel,
    Water,
}

/// The struck face over the base.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Finish {
    #[default]
    Bare,
    /// A coat of paint. A strike chips it and shows the base beneath.
    Paint,
    /// A face of another material, such as planks over an earth berm. The
    /// face takes the mark and makes the sound. The base stops the round.
    Facing(Base),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Material {
    pub base: Base,
    pub finish: Finish,
}

impl Base {
    pub const ALL: [Base; 8] = [
        Base::Glass,
        Base::Wood,
        Base::Masonry,
        Base::Steel,
        Base::Earth,
        Base::Turf,
        Base::Gravel,
        Base::Water,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Base::Glass => "glass",
            Base::Wood => "wood",
            Base::Masonry => "masonry",
            Base::Steel => "steel",
            Base::Earth => "earth",
            Base::Turf => "turf",
            Base::Gravel => "gravel",
            Base::Water => "water",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name() == name)
    }

    /// The depth of this material that a round passes through at full
    /// muzzle energy. The depth falls in proportion to the energy left.
    /// Ground, water and berms stop every round.
    pub fn penetration(self) -> f32 {
        match self {
            Base::Glass => 0.6,
            Base::Wood => 0.35,
            Base::Masonry => 0.08,
            Base::Steel => 0.012,
            Base::Earth | Base::Turf | Base::Gravel | Base::Water => 0.,
        }
    }
}

impl Material {
    pub const fn bare(base: Base) -> Self {
        Self {
            base,
            finish: Finish::Bare,
        }
    }

    pub const fn painted(base: Base) -> Self {
        Self {
            base,
            finish: Finish::Paint,
        }
    }

    /// The material that takes the mark and makes the sound.
    pub fn face(self) -> Base {
        match self.finish {
            Finish::Facing(face) => face,
            Finish::Bare | Finish::Paint => self.base,
        }
    }

    pub fn is_painted(self) -> bool {
        self.finish == Finish::Paint
    }

    /// See [`Base::penetration`]. The finish never changes the cover.
    pub fn penetration(self) -> f32 {
        self.base.penetration()
    }

    /// Reads a map's material: `masonry`, `painted wood` or `wood over
    /// earth`.
    pub fn parse(spec: &str) -> Option<Self> {
        let spec = spec.trim();
        if let Some(base) = spec.strip_prefix("painted ") {
            return Some(Self::painted(Base::parse(base.trim())?));
        }
        if let Some((face, base)) = spec.split_once(" over ") {
            let (face, base) = (Base::parse(face.trim())?, Base::parse(base.trim())?);
            return Some(if face == base {
                Self::bare(base)
            } else {
                Self {
                    base,
                    finish: Finish::Facing(face),
                }
            });
        }
        Base::parse(spec).map(Self::bare)
    }

    /// The material a solid of this name is made of. None for a name that
    /// nobody has classified. Every solid name, converted-map surface, door
    /// leaf and window has one.
    pub fn of_name(name: &str) -> Option<Self> {
        use Base::*;
        Some(match name {
            "glass" | "window" => Self::bare(Glass),
            // A door leaf is painted unless the map says otherwise.
            "door" => Self::painted(Wood),
            "wood" | "post" | "timber" | "beam" | "gable" | "ridge" | "threshold" | "step"
            | "crawlspace" | "siding" | "trunk" | "counter" => Self::bare(Wood),
            "stone" | "brick" | "wall" | "lintel" | "roof" | "facade" | "stucco" | "concrete"
            | "cobble" | "parapet" | "column" | "balcony" | "arch" | "floor" | "ceiling"
            | "partition" | "stair" | "platform" => Self::bare(Masonry),
            "metal" | "board" | "moving plate" | "rail" | "rail support" => Self::bare(Steel),
            "shutter" => Self::painted(Steel),
            // The Range backstop: planks over an earth berm.
            "backstop" => Self {
                base: Earth,
                finish: Finish::Facing(Wood),
            },
            "ground" | "bank" | "dirt" => Self::bare(Earth),
            "grass" | "lawn" => Self::bare(Turf),
            "asphalt" | "gravel" => Self::bare(Gravel),
            "water" => Self::bare(Water),
            _ => return None,
        })
    }

    /// [`Material::of_name`], or bare masonry for a name nobody has
    /// classified.
    pub fn named(name: &str) -> Self {
        Self::of_name(name).unwrap_or_default()
    }
}

impl std::fmt::Display for Material {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.finish {
            Finish::Bare => f.write_str(self.base.name()),
            Finish::Paint => write!(f, "painted {}", self.base.name()),
            Finish::Facing(face) => write!(f, "{} over {}", face.name(), self.base.name()),
        }
    }
}

/// Maps write a material as its spec, such as `"painted wood"`. An
/// unknown one fails to load, so a typo cannot turn steel cover into the
/// default.
impl serde::Serialize for Material {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for Material {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let spec = <std::borrow::Cow<'de, str>>::deserialize(d)?;
        Self::parse(&spec)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown material '{spec}'")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_material_reads_back_as_written_and_unknown_ones_are_refused() {
        for base in Base::ALL {
            let finishes = Base::ALL.map(Finish::Facing);
            for finish in [Finish::Bare, Finish::Paint].into_iter().chain(finishes) {
                if finish == Finish::Facing(base) {
                    continue;
                }
                let material = Material { base, finish };
                assert_eq!(Material::parse(&material.to_string()), Some(material));
            }
        }
        assert_eq!(
            Material::parse("wood over wood"),
            Some(Material::bare(Base::Wood))
        );
        for bad in [
            "",
            "plastic",
            "painted",
            "painted plastic",
            "wood over",
            "over earth",
        ] {
            assert_eq!(Material::parse(bad), None, "{bad:?}");
        }
        // A map writes the spec; an unknown one fails to load.
        let painted: Material = serde_json::from_str("\"painted wood\"").unwrap();
        assert_eq!(painted, Material::painted(Base::Wood));
        assert_eq!(serde_json::to_string(&painted).unwrap(), "\"painted wood\"");
        assert!(serde_json::from_str::<Material>("\"plastic\"").is_err());
    }

    #[test]
    fn paint_and_facings_change_the_face_but_never_the_cover() {
        let painted = Material::parse("painted wood").unwrap();
        assert!(painted.is_painted());
        assert_eq!(painted.face(), Base::Wood);
        assert_eq!(
            painted.penetration(),
            Material::bare(Base::Wood).penetration()
        );
        let backstop = Material::named("backstop");
        assert_eq!(backstop.face(), Base::Wood);
        assert_eq!(backstop.penetration(), 0.);
        assert_eq!(Material::named("door"), painted);
        assert_eq!(Material::named("shutter").face(), Base::Steel);
        // Stronger materials stop rounds in less depth.
        let depth = |b: Base| b.penetration();
        assert!(depth(Base::Glass) > depth(Base::Wood));
        assert!(depth(Base::Wood) > depth(Base::Masonry));
        assert!(depth(Base::Masonry) > depth(Base::Steel));
        assert!(depth(Base::Steel) > depth(Base::Earth));
    }
}
