//! Generazione di password e stima della loro robustezza.
//!
//! Due cose separate e volutamente semplici da provare:
//! - [`generate_with`] prende la sorgente di casualità dall'esterno, così i test
//!   possono essere deterministici e la produzione usa `getrandom`.
//! - [`strength_bits`] è una stima, non un certificato: serve a dare un'idea
//!   nell'interfaccia, non a dichiarare una password sicura.

const LOWER_FULL: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER_FULL: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS_FULL: &str = "0123456789";
const SYMBOLS_FULL: &str = "!@#$%^&*-_=+?.,:;";

// stesse classi senza i caratteri che si confondono a leggere: l, I, 1, O, 0
const LOWER_CLEAR: &str = "abcdefghijkmnopqrstuvwxyz";
const UPPER_CLEAR: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ";
const DIGITS_CLEAR: &str = "23456789";

/// Che password generare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub len: usize,
    pub lower: bool,
    pub upper: bool,
    pub digits: bool,
    pub symbols: bool,
    /// Evita i caratteri che si leggono male (l/I/1, O/0).
    pub avoid_ambiguous: bool,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            len: 24,
            lower: true,
            upper: true,
            digits: true,
            symbols: true,
            avoid_ambiguous: true,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum GeneratorError {
    /// Nessuna classe di caratteri scelta.
    NoClasses,
    /// Non c'è spazio per un carattere di ogni classe scelta.
    TooShort { classes: usize, len: usize },
    /// La sorgente casuale ha rifiutato di dare un numero.
    NoRandomness,
}

impl std::fmt::Display for GeneratorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoClasses => f.write_str("nessuna classe di caratteri selezionata"),
            Self::TooShort { classes, len } => {
                write!(f, "troppo corta: {len} caratteri per {classes} classi")
            }
            Self::NoRandomness => f.write_str("sorgente casuale non disponibile"),
        }
    }
}

impl Recipe {
    /// Le classi attive, come insiemi di caratteri.
    pub fn classes(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.lower {
            out.push(if self.avoid_ambiguous { LOWER_CLEAR } else { LOWER_FULL });
        }
        if self.upper {
            out.push(if self.avoid_ambiguous { UPPER_CLEAR } else { UPPER_FULL });
        }
        if self.digits {
            out.push(if self.avoid_ambiguous { DIGITS_CLEAR } else { DIGITS_FULL });
        }
        if self.symbols {
            out.push(SYMBOLS_FULL);
        }
        out
    }

    /// Quanti bit di entropia promette una password di questa lunghezza.
    pub fn entropy_bits(&self) -> f64 {
        let alphabet: usize = self.classes().iter().map(|c| c.chars().count()).sum();
        if alphabet < 2 || self.len == 0 {
            return 0.0;
        }
        self.len as f64 * (alphabet as f64).log2()
    }
}

/// Genera una password. `next` deve restituire un numero uniforme in `[0, n)`:
/// passare la casualità dall'esterno rende questa funzione provabile.
pub fn generate_with(recipe: &Recipe, mut next: impl FnMut(u32) -> Option<u32>) -> Result<String, GeneratorError> {
    let classes = recipe.classes();
    if classes.is_empty() {
        return Err(GeneratorError::NoClasses);
    }
    if recipe.len < classes.len() {
        return Err(GeneratorError::TooShort { classes: classes.len(), len: recipe.len });
    }

    let pick = |set: &str, next: &mut dyn FnMut(u32) -> Option<u32>| -> Result<char, GeneratorError> {
        let n = set.chars().count() as u32;
        let i = next(n).ok_or(GeneratorError::NoRandomness)? % n;
        set.chars().nth(i as usize).ok_or(GeneratorError::NoRandomness)
    };

    let mut out: Vec<char> = Vec::with_capacity(recipe.len);
    // un carattere per classe, così nessuna classe resta fuori per sfortuna
    for set in &classes {
        out.push(pick(set, &mut next)?);
    }
    // il resto dal calderone di tutte le classi
    let all: String = classes.concat();
    while out.len() < recipe.len {
        out.push(pick(&all, &mut next)?);
    }

    // mescolamento di Fisher-Yates: senza, le prime posizioni seguirebbero
    // l'ordine delle classi
    for i in (1..out.len()).rev() {
        let j = next((i + 1) as u32).ok_or(GeneratorError::NoRandomness)? as usize % (i + 1);
        out.swap(i, j);
    }
    Ok(out.into_iter().collect())
}

/// Come [`generate_with`], con la casualità del sistema.
pub fn generate(recipe: &Recipe) -> Result<String, GeneratorError> {
    generate_with(recipe, uniform_from_system)
}

fn uniform_from_system(n: u32) -> Option<u32> {
    if n <= 1 {
        return Some(0);
    }
    // rifiuto dei valori che introdurrebbero uno sbilanciamento
    let limit = u32::MAX - (u32::MAX % n);
    let mut buf = [0u8; 4];
    for _ in 0..64 {
        getrandom::fill(&mut buf).ok()?;
        let value = u32::from_ne_bytes(buf);
        if value < limit {
            return Some(value % n);
        }
    }
    None
}

/// Stima grezza dell'entropia di una password qualsiasi, in bit.
/// Conta le classi di caratteri presenti e la lunghezza: è una stima, non un
/// giudizio — "password123" non diventa forte perché ha lettere e cifre.
pub fn strength_bits(password: &str) -> f64 {
    let len = password.chars().count();
    if len == 0 {
        return 0.0;
    }
    let mut alphabet = 0usize;
    if password.chars().any(|c| c.is_ascii_lowercase()) {
        alphabet += 26;
    }
    if password.chars().any(|c| c.is_ascii_uppercase()) {
        alphabet += 26;
    }
    if password.chars().any(|c| c.is_ascii_digit()) {
        alphabet += 10;
    }
    if password.chars().any(|c| !c.is_ascii_alphanumeric()) {
        alphabet += 33;
    }
    let alphabet = alphabet.max(2) as f64;
    len as f64 * alphabet.log2()
}

/// Come si legge una password a colpo d'occhio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    Weak,
    Fair,
    Strong,
}

impl Strength {
    pub fn of(password: &str) -> Self {
        match strength_bits(password) {
            b if b < 60.0 => Strength::Weak,
            b if b < 90.0 => Strength::Fair,
            _ => Strength::Strong,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sorgente finta: restituisce sempre il valore più alto, poi scorre.
    fn counting() -> impl FnMut(u32) -> Option<u32> {
        let mut i = 0u32;
        move |n| {
            i = i.wrapping_add(1);
            Some(i % n.max(1))
        }
    }

    #[test]
    fn la_lunghezza_e_quella_chiesta() {
        let r = Recipe { len: 40, ..Recipe::default() };
        assert_eq!(generate_with(&r, counting()).unwrap().chars().count(), 40);
    }

    #[test]
    fn ogni_classe_compare_almeno_una_volta() {
        for len in [4usize, 5, 12, 30] {
            let r = Recipe { len, ..Recipe::default() };
            let pw = generate_with(&r, counting()).unwrap();
            assert!(pw.chars().any(|c| c.is_ascii_lowercase()), "{pw}");
            assert!(pw.chars().any(|c| c.is_ascii_uppercase()), "{pw}");
            assert!(pw.chars().any(|c| c.is_ascii_digit()), "{pw}");
            assert!(pw.chars().any(|c| !c.is_ascii_alphanumeric()), "{pw}");
        }
    }

    #[test]
    fn niente_caratteri_ambigui_quando_sono_esclusi() {
        let r = Recipe { len: 200, avoid_ambiguous: true, ..Recipe::default() };
        let pw = generate_with(&r, counting()).unwrap();
        for vietato in ['l', 'I', '1', 'O', '0'] {
            assert!(!pw.contains(vietato), "{vietato} non doveva esserci: {pw}");
        }
    }

    #[test]
    fn una_sola_classe_si_usa_da_sola() {
        let r = Recipe { len: 16, lower: true, upper: false, digits: false, symbols: false, avoid_ambiguous: false };
        let pw = generate_with(&r, counting()).unwrap();
        assert!(pw.chars().all(|c| c.is_ascii_lowercase()), "{pw}");
    }

    #[test]
    fn gli_errori_si_vedono() {
        let nessuna = Recipe { lower: false, upper: false, digits: false, symbols: false, ..Recipe::default() };
        assert_eq!(generate_with(&nessuna, counting()), Err(GeneratorError::NoClasses));
        let corta = Recipe { len: 2, ..Recipe::default() };
        assert_eq!(
            generate_with(&corta, counting()),
            Err(GeneratorError::TooShort { classes: 4, len: 2 })
        );
        let r = Recipe::default();
        assert_eq!(generate_with(&r, |_| None), Err(GeneratorError::NoRandomness));
    }

    #[test]
    fn la_stima_di_entropia_cresce_con_lunghezza_e_varieta() {
        let sola_cifra = strength_bits("123456");
        let mista = strength_bits("aB3!xY9@");
        let lunga = strength_bits(&generate_with(&Recipe::default(), counting()).unwrap());
        assert!(sola_cifra < mista, "{sola_cifra} vs {mista}");
        assert!(mista < lunga, "{mista} vs {lunga}");
        assert_eq!(strength_bits(""), 0.0);
    }

    #[test]
    fn le_soglie_di_giudizio_hanno_senso() {
        assert_eq!(Strength::of("1234"), Strength::Weak);
        assert_eq!(Strength::of("cavallo-batteria-graffetta-2026"), Strength::Strong);
        assert_eq!(Recipe::default().entropy_bits() > 100.0, true);
    }
}
