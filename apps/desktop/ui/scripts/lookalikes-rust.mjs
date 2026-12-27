import { writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { LOOKALIKES } from "../src/lib/plugins/lookalikes.ts";

const target = resolve(dirname(fileURLToPath(import.meta.url)), "../../../../crates/rcord-proto/src/lookalike_forms.rs");

const named = (text) => /^[\p{L}\p{N}\p{M}_.-]+$/u.test(text);
const escape = (text) =>
  Array.from(text, (char) => (char.codePointAt(0) < 0x7f ? char : `\\u{${char.codePointAt(0).toString(16).toUpperCase()}}`)).join("");

const groups = new Map();
for (const [form, letters] of LOOKALIKES) {
  if (form.codePointAt(0) >= 0x80 && named(letters) && /^[\p{L}\p{N}\p{M}\p{So}\p{Cn}]$/u.test(form) && form.normalize("NFKC") === form) {
    groups.set(letters, [...(groups.get(letters) ?? []), form]);
  }
}
const rows = [...groups].map(([letters, forms]) => `    ("${escape(letters)}", "${escape(forms.join(""))}"),`);

writeFileSync(target, ["pub(crate) const FORMS: &[(&str, &str)] = &[", ...rows, "];", ""].join("\n"));
