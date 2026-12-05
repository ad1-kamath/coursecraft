//! The fixed table of open families, their faces and the stand-in names.

use coursecraft_course::FontStyle;

use crate::{OpenFace, OpenFamily};

/// Declares the four faces of one family, stored as
/// `fonts/<slug>/{regular,bold,italic,bold-italic}.ttf`.
macro_rules! family {
    ($name:literal, $slug:literal) => {
        OpenFamily {
            name: $name,
            slug: $slug,
            faces: &[
                OpenFace {
                    style: FontStyle::Regular,
                    file: concat!($slug, "/regular.ttf"),
                },
                OpenFace {
                    style: FontStyle::Bold,
                    file: concat!($slug, "/bold.ttf"),
                },
                OpenFace {
                    style: FontStyle::Italic,
                    file: concat!($slug, "/italic.ttf"),
                },
                OpenFace {
                    style: FontStyle::BoldItalic,
                    file: concat!($slug, "/bold-italic.ttf"),
                },
            ],
        }
    };
}

/// Every shipped family. Open Sans is not here: `google/fonts` holds it only as a
/// variable font, and the renderer draws a variable font at its default instance only.
/// Roboto is not here either: its last static faces there are under Apache 2.0, not OFL.
pub(crate) static FAMILIES: &[OpenFamily] = &[
    family!("Lato", "lato"),
    family!("Montserrat", "montserrat"),
    family!("Poppins", "poppins"),
    family!("Nunito", "nunito"),
    family!("Raleway", "raleway"),
    family!("Merriweather", "merriweather"),
    family!("Source Sans 3", "source-sans-3"),
    family!("Carlito", "carlito"),
    family!("Gelasio", "gelasio"),
    family!("Liberation Sans", "liberation-sans"),
    family!("Liberation Serif", "liberation-serif"),
    family!("Liberation Mono", "liberation-mono"),
];

/// Names a course uses that no open family carries, and the family (by slug) that
/// stands in for each. The design's Open Sans rows (Segoe UI, Tahoma, Verdana,
/// Trebuchet MS, Articulate) point at Source Sans 3, the closest shipped humanist sans,
/// since Open Sans is not shipped.
pub(crate) static STAND_INS: &[(&str, &str)] = &[
    ("Calibri", "carlito"),
    ("Arial", "liberation-sans"),
    ("Helvetica", "liberation-sans"),
    ("Helvetica Neue", "liberation-sans"),
    ("Times New Roman", "liberation-serif"),
    ("Times", "liberation-serif"),
    ("Courier New", "liberation-mono"),
    ("Courier", "liberation-mono"),
    ("Georgia", "gelasio"),
    ("Century Gothic", "montserrat"),
    ("Futura", "montserrat"),
    ("Avenir", "montserrat"),
    ("Gotham", "montserrat"),
    ("Myriad Pro", "source-sans-3"),
    ("Source Sans Pro", "source-sans-3"),
    ("Segoe UI", "source-sans-3"),
    ("Tahoma", "source-sans-3"),
    ("Verdana", "source-sans-3"),
    ("Trebuchet MS", "source-sans-3"),
    ("Articulate", "source-sans-3"),
    ("Cambria", "merriweather"),
    ("Garamond", "merriweather"),
    ("Book Antiqua", "merriweather"),
    ("Palatino Linotype", "merriweather"),
    ("Franklin Gothic", "nunito"),
    ("Arial Rounded MT Bold", "nunito"),
    ("Gill Sans", "lato"),
];

/// Names never matched: Inter is CourseCraft's own font, and Open Sans is the legacy
/// default, drawn with the theme font.
pub(crate) static SKIPPED: &[&str] = &["Inter", "Open Sans"];

/// The font files and licences, embedded with the `bundled` feature.
#[cfg(feature = "bundled")]
pub(crate) mod bundled {
    macro_rules! faces {
        ($($slug:literal),* $(,)?) => {
            pub(crate) static FACES: &[(&str, &[u8])] = &[$(
                (concat!($slug, "/regular.ttf"), include_bytes!(concat!("../fonts/", $slug, "/regular.ttf"))),
                (concat!($slug, "/bold.ttf"), include_bytes!(concat!("../fonts/", $slug, "/bold.ttf"))),
                (concat!($slug, "/italic.ttf"), include_bytes!(concat!("../fonts/", $slug, "/italic.ttf"))),
                (concat!($slug, "/bold-italic.ttf"), include_bytes!(concat!("../fonts/", $slug, "/bold-italic.ttf"))),
            )*];
            pub(crate) static LICENCES: &[(&str, &str)] = &[$(
                ($slug, include_str!(concat!("../fonts/", $slug, "/OFL.txt"))),
            )*];
        };
    }

    faces!(
        "lato",
        "montserrat",
        "poppins",
        "nunito",
        "raleway",
        "merriweather",
        "source-sans-3",
        "carlito",
        "gelasio",
        "liberation-sans",
        "liberation-serif",
        "liberation-mono",
    );
}
