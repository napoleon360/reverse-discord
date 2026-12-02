export type AuthMode = "login" | "register";

export type PasswordIssue = "too_short" | "too_long" | "matches_username" | "common" | "repetitive";

export type PasswordChecks = {
  length: boolean;
  distinct: boolean;
  uncommon: boolean;
  varied: boolean;
};

export type PasswordStrength = {
  score: 0 | 1 | 2 | 3 | 4;
  label: string;
};

export type PastedCode = { kind: "totp" | "backup"; value: string };

export const PASSWORD_MIN_CHARS = 12;
export const PASSWORD_MAX_CHARS = 128;
export const USERNAME_MIN_CHARS = 2;
export const USERNAME_MAX_CHARS = 32;
export const TOTP_DIGITS = 6;
export const BACKUP_CODE_CHARS = 16;

export const COMMON_PASSWORDS: readonly string[] = [
  "password", "passw0rd", "motdepasse", "123456", "1234567", "12345678", "123456789", "1234567890",
  "12345678910", "123123", "111111", "000000", "654321", "666666", "987654321", "qwerty",
  "qwertyuiop", "azerty", "azertyuiop", "asdfgh", "asdfghjkl", "qwertz", "zxcvbnm", "abc123",
  "abcdef", "abcdefgh", "iloveyou", "jetaime", "monkey", "dragon", "letmein", "welcome", "bienvenue",
  "football", "baseball", "soccer", "basketball", "master", "shadow", "sunshine", "princess",
  "superman", "batman", "starwars", "pokemon", "minecraft", "fortnite", "roblox", "discord", "rcord",
  "admin", "administrator", "administrateur", "root", "toor", "changeme", "default", "secret",
  "access", "login", "guest", "test", "testing", "trustno1", "whatever", "freedom", "hello",
  "bonjour", "salut", "soleil", "chocolat", "doudou", "loveme", "lovely", "michael", "jordan",
  "charlie", "thomas", "nicolas", "marseille", "paris", "france", "liverpool", "chelsea", "arsenal",
  "barcelona", "computer", "internet", "samsung", "google", "apple", "microsoft", "windows", "linux",
  "ubuntu", "raspberry", "raspberrypi", "hunter", "hunter2", "killer", "ninja", "mustang", "harley",
  "ranger", "matrix", "summer", "winter", "spring", "autumn", "flower", "cookie", "cheese", "pepper",
  "ginger", "butterfly", "purple", "orange", "banana", "correcthorsebatterystaple", "zaq12wsx",
  "1q2w3e4r", "1qaz2wsx",
];

export const KEYBOARD_ROWS: readonly string[] = [
  "qwertyuiopasdfghjklzxcvbnm",
  "azertyuiopqsdfghjklmwxcvbn",
  "qwertzuiopasdfghjklyxcvbnm",
  "1234567890",
  "abcdefghijklmnopqrstuvwxyz",
  "1qaz2wsx3edc4rfv5tgb6yhn7ujm8ik9ol0p",
];

export const STRENGTH_LABELS: readonly string[] = ["", "Trop faible", "Correct", "Solide", "Excellent"];

const COMMON = new Set<string>(COMMON_PASSWORDS);
const ALPHANUMERIC = /^[\p{Alphabetic}\p{N}]$/u;
const USERNAME_CHAR = /^[\p{Alphabetic}\p{N}_.-]$/u;
const CODE_SEPARATORS = /[\s\u2010-\u2015\u2212-]/gu;
const LEET: Readonly<Record<string, string>> = {
  "0": "o",
  "1": "i",
  "3": "e",
  "4": "a",
  "5": "s",
  "7": "t",
  "@": "a",
  $: "s",
};
const BACKUP_ALPHABET = /^[a-z2-7]+$/;

function codePoints(text: string): string[] {
  return Array.from(text);
}

function lowered(text: string): string[] {
  return codePoints(text).flatMap((character) => codePoints(character.toLowerCase()));
}

function isAlphanumeric(character: string): boolean {
  return ALPHANUMERIC.test(character);
}

function lettersAndDigits(text: string): string {
  return lowered(text).filter(isAlphanumeric).join("");
}

function leet(character: string): string {
  return LEET[character] ?? character;
}

function trimAsciiDigits(text: string): string {
  return text.replace(/^[0-9]+/, "").replace(/[0-9]+$/, "");
}

function asciiLower(text: string): string {
  return text.replace(/[A-Z]/g, (letter) => letter.toLowerCase());
}

function utf8Length(text: string): number {
  return new TextEncoder().encode(text).length;
}

function smallestPeriod(characters: readonly string[]): number {
  for (let period = 1; period <= characters.length; period += 1) {
    if (characters.length % period !== 0) {
      continue;
    }
    let repeats = true;
    for (let index = period; index < characters.length; index += 1) {
      if (characters[index] !== characters[index % period]) {
        repeats = false;
        break;
      }
    }
    if (repeats) {
      return period;
    }
  }
  return characters.length;
}

export function isCommonPassword(password: string): boolean {
  const plain = lettersAndDigits(password);
  const unleeted = lowered(password).map(leet).filter(isAlphanumeric).join("");
  const core = trimAsciiDigits(plain);
  const unleetedCore = codePoints(core).map(leet).join("");
  return [plain, core, unleeted, unleetedCore].some((candidate) => candidate !== "" && COMMON.has(candidate));
}

export function isRepetitivePassword(password: string): boolean {
  const characters = lowered(password);
  if (new Set(characters).size < 5) {
    return true;
  }
  if (smallestPeriod(characters) <= 4) {
    return true;
  }
  const compact = lettersAndDigits(password);
  const points = codePoints(compact).map((character) => character.codePointAt(0) ?? 0);
  if (points.length >= 2) {
    let steady = 0;
    for (let index = 1; index < points.length; index += 1) {
      if (Math.abs(points[index] - points[index - 1]) <= 1) {
        steady += 1;
      }
    }
    if (steady * 5 >= (points.length - 1) * 4) {
      return true;
    }
  }
  return (
    utf8Length(compact) >= 6 &&
    KEYBOARD_ROWS.some((row) => {
      const doubled = `${row}${row}`;
      const reversed = codePoints(doubled).reverse().join("");
      return doubled.includes(compact) || reversed.includes(compact);
    })
  );
}

export function matchesUsername(password: string, username: string): boolean {
  const name = lettersAndDigits(username);
  const secret = lettersAndDigits(password);
  if (name === "") {
    return false;
  }
  if (secret === name || asciiLower(password.trim()) === asciiLower(username.trim())) {
    return true;
  }
  const nameLength = codePoints(name).length;
  return nameLength >= 3 && secret.includes(name) && codePoints(secret).length - nameLength < 6;
}

export function passwordIssue(password: string, username: string): PasswordIssue | null {
  const length = codePoints(password).length;
  if (length < PASSWORD_MIN_CHARS) {
    return "too_short";
  }
  if (length > PASSWORD_MAX_CHARS) {
    return "too_long";
  }
  if (matchesUsername(password, username)) {
    return "matches_username";
  }
  if (isCommonPassword(password)) {
    return "common";
  }
  if (isRepetitivePassword(password)) {
    return "repetitive";
  }
  return null;
}

export function passwordChecks(password: string, username: string): PasswordChecks {
  const length = codePoints(password).length;
  const filled = length > 0;
  return {
    length: length >= PASSWORD_MIN_CHARS && length <= PASSWORD_MAX_CHARS,
    distinct: filled && !matchesUsername(password, username),
    uncommon: filled && !isCommonPassword(password),
    varied: filled && !isRepetitivePassword(password),
  };
}

function poolSize(password: string): number {
  let pool = 0;
  if (/[a-z]/.test(password)) {
    pool += 26;
  }
  if (/[A-Z]/.test(password)) {
    pool += 26;
  }
  if (/[0-9]/.test(password)) {
    pool += 10;
  }
  if (/[\x20-\x2f\x3a-\x40\x5b-\x60\x7b-\x7e]/.test(password)) {
    pool += 33;
  }
  if (/[^\x00-\x7f]/.test(password)) {
    pool += 64;
  }
  return Math.max(pool, 2);
}

export function passwordStrength(password: string, username: string): PasswordStrength {
  if (password === "") {
    return { score: 0, label: STRENGTH_LABELS[0] };
  }
  if (passwordIssue(password, username) !== null) {
    return { score: 1, label: STRENGTH_LABELS[1] };
  }
  const bits = codePoints(password).length * Math.log2(poolSize(password));
  const score = bits < 64 ? 2 : bits < 90 ? 3 : 4;
  return { score, label: STRENGTH_LABELS[score] };
}

export function issueMessage(issue: PasswordIssue): string {
  switch (issue) {
    case "too_short":
      return `Le mot de passe doit compter au moins ${PASSWORD_MIN_CHARS} caractères.`;
    case "too_long":
      return `Le mot de passe ne peut pas dépasser ${PASSWORD_MAX_CHARS} caractères.`;
    case "matches_username":
      return "Le mot de passe ne doit pas reprendre votre nom d'utilisateur (ajoutez au moins 6 autres lettres ou chiffres).";
    case "common":
      return "Ce mot de passe figure parmi les plus courants : choisissez-en un autre.";
    case "repetitive":
      return "Ce mot de passe est trop prévisible (répétition, suite ou rangée du clavier).";
  }
}

export function usernameIssue(raw: string, mode: AuthMode): string | null {
  const name = raw.trim();
  if (name === "") {
    return "Indiquez votre nom d'utilisateur.";
  }
  if (mode === "login") {
    return null;
  }
  const characters = codePoints(name);
  const valid =
    characters.length >= USERNAME_MIN_CHARS &&
    characters.length <= USERNAME_MAX_CHARS &&
    characters.every((character) => USERNAME_CHAR.test(character));
  return valid
    ? null
    : `De ${USERNAME_MIN_CHARS} à ${USERNAME_MAX_CHARS} caractères : lettres, chiffres, « _ », « - » ou « . », sans espace.`;
}

export function loginPasswordIssue(password: string): string | null {
  return password === "" ? "Indiquez votre mot de passe." : null;
}

export function totpDigits(raw: string): string {
  return raw.replace(/[^0-9]/g, "").slice(0, TOTP_DIGITS);
}

export function backupCode(raw: string): string | null {
  const compact = raw.replace(CODE_SEPARATORS, "").toLowerCase();
  if (compact.length !== BACKUP_CODE_CHARS || !BACKUP_ALPHABET.test(compact)) {
    return null;
  }
  return compact.match(/.{4}/g)?.join("-") ?? null;
}

export function pastedCode(raw: string): PastedCode | null {
  const compact = raw.replace(CODE_SEPARATORS, "");
  if (compact.length === TOTP_DIGITS && /^[0-9]+$/.test(compact)) {
    return { kind: "totp", value: compact };
  }
  const backup = backupCode(raw);
  return backup === null ? null : { kind: "backup", value: backup };
}

export function codeReady(code: string, backup: boolean): boolean {
  return backup ? backupCode(code) !== null : totpDigits(code).length === TOTP_DIGITS && /^[0-9]+$/.test(code);
}

export function serverLabel(raw: string): string | null {
  const text = raw.trim();
  if (text === "") {
    return null;
  }
  try {
    return new URL(/^[a-z][a-z0-9+.-]*:\/\//i.test(text) ? text : `https://${text}`).host || null;
  } catch {
    return null;
  }
}
