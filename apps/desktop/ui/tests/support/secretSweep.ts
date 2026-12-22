import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { parse } from "svelte/compiler";
import ts from "typescript";
import { sensitiveScreenShown } from "../../src/lib/protectedScreen.ts";
import { MarkupNode, onDocument } from "./markup.ts";

export type Exemption = readonly [file: string, shows: string, reason: string];
export type Finding = { file: string; line: number; shows: string; why: string };
export type Report = { fields: number; displays: number; secretFields: number; secretDisplays: number; findings: Finding[]; spent: Set<Exemption> };

type Tree = { readonly type: string; readonly start: number; readonly end: number; readonly [key: string]: unknown };
type Choice = { value: string | null; needs: string[] };
type Place = { elements: Tree[]; conditions: ReadonlySet<string>; snippet: string | null; scope: Scope; before: Tree | null; lead: Tree | null };
type Scope = ReadonlyMap<string, Tree>;

const SOURCES = new URL("../../src/", import.meta.url);
const JUDGED = ["type", "autocomplete", "hidden", "data-rcord-protected"];
const TEXTLESS = new Set(["checkbox", "radio", "range", "color", "file", "button", "submit", "reset", "image", "hidden", "date", "datetime-local", "time", "month", "week"]);
const SECRET_TOKENS = new Set(["current-password", "new-password", "one-time-code"]);
const SHOWN_ATTRIBUTE = /^(?:value|title|alt|placeholder|href|src|srcdoc|poster|content|d|aria-label|aria-description|data-.+)$/;
const SECRET_WORD = /^(?:tokens?|jetons?|secrets?|passwords?|passwd|passphrases?|passcodes?|otp|totp|recovery|backup|credentials?|authenticator|fingerprints?|mnemonic|digits|qr)$/;
const KEY_WORD = /^(?:api|private|restore|recovery|backup|secret|signing|encryption|access)$/;
const OTHER_HEAD = /^(?:errors?|results?|notice|issue|problem|strength|checks|state|status|score|lock|uploader|kind|label|count|length|size|min|max|busy|at)$/;
const FIELD_WORDS = /mots? de passe|phrase (?:secrète|de (?:passe|récupération|restauration))|codes? (?:de (?:secours|récupération|connexion|sécurité|vérification|confirmation)|d['’](?:activation|appairage|association)|à usage unique|à .{0,16}chiffres|2fa|unique|reçus?)|clés? (?:de (?:restauration|récupération|sauvegarde|chiffrement|signature|diffusion|flux|licence)|secrètes?|privées?|d['’](?:accès|activation|api))|jetons?|passphrase|passw|passcode|\btoken\b|secret|\bt?otp\b|one.?time|recovery|credential|api.?key|\bpin\b/i;
const CAPTION = /mots? de passe|phrase (?:secrète|de (?:passe|récupération|restauration))|codes? (?:de (?:secours|récupération|connexion|sécurité|session|confirmation|vérification)|d['’](?:activation|appairage|association)|à usage unique|pin)|clés? (?:de (?:restauration|récupération|configuration|sauvegarde|chiffrement|signature|diffusion|flux|licence)|secrètes?|privées?|d['’](?:accès|activation|api))|(?:adresse|lien) privée?|jetons?|empreinte|authentificateur|ne ser(?:a|ont) plus (?:jamais )?(?:affich|montr)|ne (?:l[ae]s? |l['’])?(?:communiquez|donnez|montrez|partagez|transmettez)|gardez-l(?:a|e|es)\b|(?:entrez|recopiez|saisissez|tapez) (?:ce|cette|votre) (?:clé|code|phrase)|\btoken\b|\bsecret\b/i;
const SECRET_PROPERTY = /^(?:.*_)?(?:token|secret|password|passphrase|backup_codes|recovery_codes?|credential|authenticator|api_?key|private_?key)$/i;
const CARRYING_PROPERTY = /^(?:.*_)?(?:url|uri|link|href|value|code|codes|key|text|data|token|secret)$/i;
const CAPTION_TAGS = new Set(["dt", "span", "label", "p", "h2", "h3", "h4", "strong", "small", "th"]);
const WRAPPERS = new Set(["TSAsExpression", "TSNonNullExpression", "TSSatisfiesExpression", "ChainExpression", "AwaitExpression", "ParenthesizedExpression"]);
const WRITTEN_BINDINGS = new Set(["innerHTML", "innerText", "textContent"]);
const COMPARISONS = new Set(["===", "!==", "==", "!=", "<", ">", "<=", ">=", "in", "instanceof"]);

function isTree(value: unknown): value is Tree {
  return typeof value === "object" && value !== null && typeof (value as { type?: unknown }).type === "string";
}

function tree(value: unknown): Tree | null {
  return isTree(value) ? value : null;
}

function trees(value: unknown): Tree[] {
  return Array.isArray(value) ? value.filter(isTree) : [];
}

function named(node: Tree | null): string {
  return typeof node?.name === "string" ? node.name : "";
}

function bare(value: unknown): Tree | null {
  let node = tree(value);
  while (node !== null && WRAPPERS.has(node.type)) {
    node = tree(node.expression) ?? tree(node.argument);
  }
  return node;
}

function functionLike(node: Tree | null): boolean {
  return node !== null && /Function/.test(node.type);
}

function wordsOf(name: string): string[] {
  return name.replace(/^\$/, "").replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/[_\-.]/g, " ").toLowerCase().split(/\s+/);
}

function secretName(name: string): boolean {
  if (/^[A-Z0-9_]+$/.test(name)) {
    return false;
  }
  const words = wordsOf(name);
  const head = words[words.length - 1];
  return !OTHER_HEAD.test(head) && (words.some((word) => SECRET_WORD.test(word)) || (/^keys?$/.test(head) && words.some((word) => KEY_WORD.test(word))));
}

function returned(value: unknown): Tree[] {
  if (Array.isArray(value)) {
    return value.flatMap(returned);
  }
  const node = tree(value);
  if (node === null || functionLike(node)) {
    return [];
  }
  if (node.type === "ReturnStatement") {
    return trees([node.argument]);
  }
  return ["body", "consequent", "alternate", "cases", "block", "handler", "finalizer"].flatMap((key) => returned(node[key]));
}

function filesUnder(folder: URL, extension: string): URL[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const url = new URL(entry.isDirectory() ? `${entry.name}/` : entry.name, folder);
    return entry.isDirectory() ? filesUnder(url, extension) : entry.name.endsWith(extension) ? [url] : [];
  });
}

export function sourceFiles(extension: ".svelte" | ".ts"): Array<{ file: string; source: string }> {
  return filesUnder(SOURCES, extension).map((url) => ({ file: fileURLToPath(url).replaceAll("\\", "/").split("/src/").slice(1).join("/src/"), source: readFileSync(url, "utf8") }));
}

function holdsSecret(node: ts.Node): boolean {
  if (ts.isPropertySignature(node) && node.type !== undefined && !/^(?:boolean|number)(?: \| null)?$/.test(node.type.getText())) {
    if (SECRET_PROPERTY.test(node.name.getText().replace(/["']/g, "").replace(/([a-z0-9])([A-Z])/g, "$1_$2"))) {
      return true;
    }
  }
  return !ts.isFunctionTypeNode(node) && (ts.forEachChild(node, (child) => holdsSecret(child) || undefined) ?? false);
}

export function secretTypes(sources: Iterable<string>): Set<string> {
  const found = new Set<string>();
  for (const source of sources) {
    for (const node of ts.createSourceFile("types.ts", source, ts.ScriptTarget.Latest, true).statements) {
      if ((ts.isTypeAliasDeclaration(node) || ts.isInterfaceDeclaration(node)) && holdsSecret(node)) {
        found.add(node.name.text);
      }
    }
  }
  return found;
}

function declaredTypes(script: string): Map<string, string> {
  const file = ts.createSourceFile("component.ts", script, ts.ScriptTarget.Latest, true);
  const shapes = new Map<string, Map<string, string>>();
  const types = new Map<string, string>();
  for (const node of file.statements) {
    if (ts.isTypeAliasDeclaration(node) && ts.isTypeLiteralNode(node.type)) {
      shapes.set(node.name.text, new Map(node.type.members.filter(ts.isPropertySignature).map((member) => [member.name.getText(), member.type?.getText() ?? ""])));
    }
  }
  for (const node of file.statements) {
    if (!ts.isVariableStatement(node)) {
      continue;
    }
    for (const { name, type, initializer } of node.declarationList.declarations) {
      if (ts.isIdentifier(name)) {
        types.set(name.text, type?.getText() ?? (initializer !== undefined && ts.isCallExpression(initializer) ? (initializer.typeArguments ?? []).map((entry) => entry.getText()).join(" ") : ""));
      } else if (ts.isObjectBindingPattern(name) && type !== undefined) {
        for (const element of name.elements) {
          types.set(element.name.getText(), shapes.get(type.getText())?.get((element.propertyName ?? element.name).getText()) ?? "");
        }
      }
    }
  }
  return types;
}

class ComponentSweep {
  private readonly file: string;
  private readonly source: string;
  private readonly carrying: ReadonlySet<string>;
  private readonly exemptions: readonly Exemption[];
  private readonly types: Map<string, string>;
  private readonly renders = new Map<string, Place[]>();
  private readonly labels = new Map<string, Tree>();
  private readonly fields: Array<{ node: Tree; place: Place }> = [];
  private readonly displays: Array<{ expression: Tree; place: Place; caption: boolean; masked: boolean }> = [];
  private readonly root: Tree;
  private readonly report: Report;

  constructor(file: string, source: string, carrying: ReadonlySet<string>, exemptions: readonly Exemption[], report: Report) {
    this.file = file;
    this.source = source;
    this.carrying = carrying;
    this.exemptions = exemptions;
    this.report = report;
    this.root = parse(source, { modern: true, filename: file }) as unknown as Tree;
    const scripts = [tree(this.root.module), tree(this.root.instance)].map((script) => tree(script?.content));
    this.types = declaredTypes(scripts.map((script) => (script === null ? "" : source.slice(script.start, script.end))).join("\n"));
    this.visit(this.root.fragment, { elements: [], conditions: new Set(), snippet: null, scope: this.scopeOf(scripts), before: null, lead: null });
  }

  private scopeOf(scripts: Array<Tree | null>): Scope {
    const scope = new Map<string, Tree>();
    for (const statement of scripts.flatMap((script) => trees(script?.body))) {
      const declaration = statement.type === "ExportNamedDeclaration" ? tree(statement.declaration) : statement;
      for (const entry of declaration?.type === "VariableDeclaration" ? trees(declaration.declarations) : []) {
        const [name, init] = [named(tree(entry.id)), tree(entry.init)];
        if (name !== "" && init !== null) {
          scope.set(name, init);
        }
      }
    }
    return scope;
  }

  private textOf(node: Tree): string {
    return this.source.slice(node.start, node.end).replace(/\s+/g, " ").trim();
  }

  private lineOf(node: Tree): number {
    return this.source.slice(0, node.start).split("\n").length;
  }

  private operands(node: Tree | null, wanted: boolean): string[] {
    if (node === null) {
      return [];
    }
    if (wanted && node.type === "LogicalExpression" && node.operator === "&&") {
      return [...this.operands(tree(node.left), true), ...this.operands(tree(node.right), true)];
    }
    return [wanted ? this.textOf(node) : `!(${this.textOf(node)})`];
  }

  private choices(value: unknown, scope: Scope, depth = 0): Choice[] | null {
    const node = bare(value);
    if (node === null || depth > 8) {
      return null;
    }
    if (node.type === "Literal") {
      const written = node.value;
      return [{ value: written === null || written === false ? null : written === true ? "" : String(written), needs: [] }];
    }
    if (node.type === "TemplateLiteral" && trees(node.expressions).length === 0) {
      return [{ value: String((trees(node.quasis)[0]?.value as { cooked?: string } | undefined)?.cooked ?? ""), needs: [] }];
    }
    if (node.type === "ConditionalExpression") {
      const test = tree(node.test);
      const sides = [this.choices(node.consequent, scope, depth + 1), this.choices(node.alternate, scope, depth + 1)];
      return sides[0] === null || sides[1] === null
        ? null
        : sides.flatMap((side, index) => (side ?? []).map((choice) => ({ value: choice.value, needs: [...this.operands(test, index === 0), ...choice.needs] })));
    }
    if (node.type === "Identifier") {
      const bound = scope.get(named(node));
      return named(node) === "undefined" ? [{ value: null, needs: [] }] : bound === undefined ? null : this.choices(bound, scope, depth + 1);
    }
    if (node.type === "CallExpression" && named(tree(node.callee)) === "$derived") {
      return this.choices(trees(node.arguments)[0], scope, depth + 1);
    }
    return null;
  }

  private attribute(node: Tree, name: string, scope: Scope): Choice[] | null {
    const found = trees(node.attributes).find((entry) => entry.type === "Attribute" && entry.name === name);
    if (found === undefined) {
      return [{ value: null, needs: [] }];
    }
    if (found.value === true) {
      return [{ value: "", needs: [] }];
    }
    const parts = Array.isArray(found.value) ? trees(found.value) : trees([found.value]);
    if (parts.every((part) => part.type === "Text")) {
      return [{ value: parts.map((part) => String(part.data)).join(""), needs: [] }];
    }
    return parts.length === 1 ? this.choices(parts[0].expression, scope) : null;
  }

  private settled(node: Tree, name: string, place: Place): string | null {
    const possible = (this.attribute(node, name, place.scope) ?? []).filter((choice) => choice.needs.every((need) => place.conditions.has(need)));
    return possible.length === 1 ? possible[0].value : null;
  }

  private recognised(place: Place, field: ReadonlyMap<string, string | null> | null): boolean {
    let last = new MarkupNode("body", null);
    const body = last;
    const elements = place.elements.filter((element) => element.type === "RegularElement");
    for (const [index, element] of elements.entries()) {
      const own = field !== null && index === elements.length - 1 ? field : null;
      const pairs = JUDGED.map((name) => [name, own?.has(name) ? (own.get(name) ?? null) : this.settled(element, name, place)] as const);
      last = new MarkupNode(named(element), last, pairs.filter((pair): pair is readonly [string, string] => pair[1] !== null));
    }
    return onDocument(body, sensitiveScreenShown);
  }

  private covered(place: Place, field: ReadonlyMap<string, string | null> | null, through: readonly string[] = []): boolean {
    if (this.recognised(place, field)) {
      return true;
    }
    const name = place.snippet;
    const sites = name === null || through.includes(name) ? [] : (this.renders.get(name) ?? []);
    return sites.length > 0 && sites.every((site) => this.covered(site, null, [...through, name ?? ""]));
  }

  private refuse(node: Tree, why: string): void {
    this.report.findings.push({ file: this.file, line: this.lineOf(node), shows: this.textOf(node).slice(0, 100), why });
  }

  private visit(value: unknown, place: Place): void {
    const node = tree(value);
    if (node === null) {
      return;
    }
    switch (node.type) {
      case "Fragment": {
        const scope = new Map(place.scope);
        let before = place.before;
        for (const entry of trees(node.nodes)) {
          if (entry.type === "ConstTag") {
            const [made] = trees(tree(entry.declaration)?.declarations);
            const init = tree(made?.init);
            if (named(tree(made?.id)) !== "" && init !== null) {
              scope.set(named(tree(made?.id)), init);
            }
          }
          this.visit(entry, { ...place, scope, before });
          if (entry.type === "RegularElement") {
            before = entry;
          }
        }
        return;
      }
      case "ExpressionTag":
        this.show(tree(node.expression), place, true, false);
        return;
      case "HtmlTag":
        this.refuse(node, "raw HTML is never read by the sweep");
        return;
      case "RenderTag": {
        const call = bare(node.expression);
        const name = named(tree(call?.callee));
        this.renders.set(name, [...(this.renders.get(name) ?? []), place]);
        for (const argument of trees(call?.arguments)) {
          this.show(argument, place, false, false);
        }
        return;
      }
      case "IfBlock": {
        const test = tree(node.test);
        this.visit(node.consequent, { ...place, conditions: new Set([...place.conditions, ...this.operands(test, true)]) });
        this.visit(node.alternate, { ...place, conditions: new Set([...place.conditions, ...this.operands(test, false)]) });
        return;
      }
      case "EachBlock": {
        const [context, list] = [tree(node.context), tree(node.expression)];
        const scope = new Map(place.scope);
        const names = context?.type === "Identifier" ? [named(context)] : trees(context?.properties).map((entry) => named(tree(entry.value)));
        for (const name of names.filter((entry) => entry !== "")) {
          if (list !== null) {
            scope.set(name, list);
          }
        }
        this.visit(node.body, { ...place, scope });
        this.visit(node.fallback, place);
        return;
      }
      case "AwaitBlock":
        for (const branch of [node.pending, node.then, node.catch]) {
          this.visit(branch, place);
        }
        return;
      case "KeyBlock":
        this.visit(node.fragment, place);
        return;
      case "SnippetBlock":
        this.visit(node.body, { ...place, snippet: named(tree(node.expression)), before: null });
        return;
      default:
        if (Array.isArray(node.attributes)) {
          this.element(node, place);
        }
    }
  }

  private element(node: Tree, place: Place): void {
    const inside: Place = { ...place, elements: [...place.elements, node], before: null, lead: place.before };
    const component = node.type === "Component" || node.type === "SvelteComponent" || node.type === "SvelteSelf";
    const masked = this.settled(node, "data-rcord-sensitive", inside) === "personal" && ["code", "output", "svg", "pre"].includes(named(node));
    for (const attribute of trees(node.attributes)) {
      if (attribute.type === "SpreadAttribute") {
        this.refuse(attribute, "spread attributes hide what the element is");
      }
      if (attribute.name === "contenteditable" || (attribute.type === "BindDirective" && WRITTEN_BINDINGS.has(String(attribute.name)))) {
        this.refuse(attribute, "text typed or written outside a field is never read by the sweep");
      }
      if (attribute.type === "UseDirective" || attribute.type === "AttachTag") {
        this.show(tree(attribute.expression), inside, false, false);
      }
      if (attribute.type !== "Attribute" || attribute.value === true || !(component ? !/^on/.test(String(attribute.name)) : SHOWN_ATTRIBUTE.test(String(attribute.name)))) {
        continue;
      }
      for (const part of Array.isArray(attribute.value) ? trees(attribute.value) : trees([attribute.value])) {
        this.show(part.type === "ExpressionTag" ? tree(part.expression) : null, inside, false, masked && !String(attribute.name).startsWith("data-"));
      }
    }
    if (node.type === "SvelteElement") {
      this.refuse(node, "a dynamic element is never read by the sweep");
    }
    if (node.type === "RegularElement" && (named(node) === "input" || named(node) === "textarea")) {
      this.fields.push({ node, place: inside });
    }
    if (named(node) === "label") {
      const target = this.attributeText(node, "for");
      if (target !== "") {
        this.labels.set(target, node);
      }
    }
    for (const entry of masked ? trees(tree(node.fragment)?.nodes) : []) {
      this.show(entry.type === "ExpressionTag" ? tree(entry.expression) : null, inside, false, true);
    }
    this.visit(node.fragment, inside);
  }

  private attributeText(node: Tree, name: string): string {
    const found = trees(node.attributes).find((entry) => entry.type === "Attribute" && entry.name === name);
    return found === undefined || found.value === true ? "" : (Array.isArray(found.value) ? trees(found.value) : trees([found.value])).map((part) => (part.type === "Text" ? String(part.data) : this.textOf(part))).join("");
  }

  private show(expression: Tree | null, place: Place, caption: boolean, masked: boolean): void {
    if (expression !== null && !functionLike(expression)) {
      this.report.displays += 1;
      this.displays.push({ expression, place, caption, masked });
    }
  }

  private plainText(node: Tree | null, deep: boolean): string {
    return trees(tree(node?.fragment)?.nodes)
      .map((entry) => (entry.type === "Text" ? String(entry.data) : deep && Array.isArray(entry.attributes) ? this.plainText(entry, true) : ""))
      .join(" ");
  }

  private captionOf(place: Place): string {
    const elements = place.elements.filter((entry) => entry.type === "RegularElement");
    const last = elements[elements.length - 1] ?? null;
    const parent = elements[elements.length - 2] ?? null;
    const announces = last !== null && ["alert", "status"].includes(this.attributeText(last, "role"));
    return [
      this.plainText(last, false),
      ...(last === null ? [] : [this.attributeText(last, "aria-label"), this.attributeText(last, "title")]),
      this.plainText(parent, false),
      CAPTION_TAGS.has(named(place.lead)) && !announces ? this.plainText(place.lead, true) : "",
    ].join(" ");
  }

  private truth(value: unknown, scope: Scope, depth = 0): boolean {
    const node = bare(value);
    if (node === null || depth > 8) {
      return false;
    }
    if (node.type === "Identifier") {
      const bound = scope.get(named(node));
      return /^boolean\b/.test(this.types.get(named(node)) ?? "") || (bound !== undefined && this.truth(bound, scope, depth + 1));
    }
    if (node.type === "CallExpression" && ["$derived", "$state"].includes(named(tree(node.callee)))) {
      return this.truth(trees(node.arguments)[0], scope, depth + 1);
    }
    return (
      (node.type === "Literal" && typeof node.value === "boolean") ||
      (node.type === "UnaryExpression" && node.operator === "!") ||
      (node.type === "BinaryExpression" && COMPARISONS.has(String(node.operator))) ||
      (node.type === "LogicalExpression" && this.truth(node.left, scope, depth + 1) && this.truth(node.right, scope, depth + 1))
    );
  }

  private names(value: unknown, scope: Scope, seen: Set<string>): string[] {
    const node = bare(value);
    if (node === null || this.truth(node, scope)) {
      return [];
    }
    const all = (...values: unknown[]): string[] => values.flatMap((entry) => this.names(entry, scope, seen));
    switch (node.type) {
      case "Identifier": {
        const name = named(node);
        const bound = seen.has(name) ? undefined : scope.get(name);
        seen.add(name);
        return [name, ...(bound === undefined ? [] : all(bound))];
      }
      case "MemberExpression": {
        const property = tree(node.property);
        const root = bare(node.object);
        const typed = root?.type === "Identifier" && node.computed !== true && CARRYING_PROPERTY.test(named(property)) && this.carries(named(root), scope);
        return [...(node.computed === true ? [] : [named(property)]), ...(typed ? ["secret"] : []), ...all(root)];
      }
      case "CallExpression": {
        const callee = bare(node.callee);
        const label = callee === null ? "" : this.textOf(callee);
        if (label === "$state" || label === "$props" || label === "$bindable") {
          return [];
        }
        if (label === "$derived.by") {
          const body = tree(trees(node.arguments)[0]?.body);
          return body?.type === "BlockStatement" ? all(...returned(body)) : all(body);
        }
        const inputs = trees(node.arguments).filter((entry) => !functionLike(entry));
        return [...(callee?.type === "MemberExpression" ? all(callee.object) : label.startsWith("$") ? [] : [label]), ...all(...inputs)];
      }
      case "ConditionalExpression":
        return all(node.consequent, node.alternate);
      case "LogicalExpression":
        return node.operator === "&&" ? all(node.right) : all(node.left, node.right);
      case "BinaryExpression":
        return node.operator === "+" ? all(node.left, node.right) : [];
      case "TemplateLiteral":
        return all(...trees(node.expressions));
      case "ArrayExpression":
        return all(...trees(node.elements));
      case "ObjectExpression":
        return all(...trees(node.properties).map((entry) => entry.value ?? entry.argument));
      default:
        return [];
    }
  }

  private carries(name: string, scope: Scope, depth = 0): boolean {
    const type = this.types.get(name) ?? "";
    if (type !== "") {
      return [...type.matchAll(/[A-Za-z_]\w*/g)].some(([word], index, words) => this.carrying.has(word) || (SECRET_PROPERTY.test(word) && new RegExp(`\\b${word}\\??:`).test(type) && words.length > index));
    }
    const bound = bare(scope.get(name));
    return bound?.type === "Identifier" && depth < 8 && this.carries(named(bound), scope, depth + 1);
  }

  private literal(value: unknown): boolean {
    const node = bare(value);
    return node === null || node.type === "Literal" || (node.type === "ConditionalExpression" && this.literal(node.consequent) && this.literal(node.alternate)) || /^[A-Z0-9_]+$/.test(this.textOf(node));
  }

  private exempted(expression: Tree): boolean {
    const shows = this.textOf(expression);
    const found = this.exemptions.find(([file, known]) => file === this.file && known === shows);
    if (found !== undefined) {
      this.report.spent.add(found);
    }
    return found !== undefined;
  }

  judge(): void {
    for (const { node, place } of this.fields) {
      this.judgeField(node, place);
    }
    for (const { expression, place, caption, masked } of this.displays) {
      const named = [...new Set(this.names(expression, place.scope, new Set()))].filter(secretName);
      const said = caption && !this.literal(expression) ? (CAPTION.exec(this.captionOf(place))?.[0] ?? null) : null;
      const reasons = [...named, ...(said === null ? [] : [said]), ...(masked ? ["masked"] : [])];
      if (reasons.length === 0) {
        continue;
      }
      this.report.secretDisplays += 1;
      if (!this.covered(place, null) && !this.exempted(expression)) {
        this.refuse(expression, `a secret is shown outside any protected screen (${reasons.join(", ")})`);
      }
    }
  }

  private judgeField(node: Tree, place: Place): void {
    this.report.fields += 1;
    if (place.elements.some((element) => element.type === "RegularElement" && this.settled(element, "hidden", place) !== null)) {
      return;
    }
    const [types, tokens] = [this.attribute(node, "type", place.scope), this.attribute(node, "autocomplete", place.scope)];
    if (types === null || tokens === null) {
      this.refuse(node, "the type or the autocomplete of this field cannot be read here");
      return;
    }
    if (types.every((choice) => TEXTLESS.has(choice.value ?? "text"))) {
      return;
    }
    const enclosing = [...place.elements].reverse().find((entry) => named(entry) === "label");
    const id = this.attributeText(node, "id");
    const bound = trees(node.attributes).filter((entry) => entry.type === "BindDirective" && entry.name === "value").flatMap((entry) => this.names(entry.expression, place.scope, new Set()));
    const said = [
      ...[enclosing, id === "" ? undefined : this.labels.get(id)].map((label) => this.plainText(label ?? null, true)),
      ...["aria-label", "placeholder", "name", "id", "data-testid", "value"].map((name) => this.attributeText(node, name)),
    ].join(" ");
    const secret = types.some((choice) => choice.value === "password") || tokens.some((choice) => (choice.value ?? "").toLowerCase().split(/\s+/).some((token) => SECRET_TOKENS.has(token))) || bound.some(secretName) || FIELD_WORDS.test(said);
    if (!secret) {
      return;
    }
    this.report.secretFields += 1;
    for (const type of types) {
      for (const token of tokens) {
        const attributes = new Map([["type", type.value], ["autocomplete", token.value]]);
        if (!this.covered(place, attributes)) {
          this.refuse(node, `a secret field escapes the rule with type ${type.value ?? "text"} and autocomplete ${token.value ?? "absent"}`);
          return;
        }
      }
    }
  }
}

export function sweep(components: Iterable<{ file: string; source: string }>, carrying: ReadonlySet<string>, exemptions: readonly Exemption[] = []): Report {
  const report: Report = { fields: 0, displays: 0, secretFields: 0, secretDisplays: 0, findings: [], spent: new Set() };
  for (const { file, source } of components) {
    new ComponentSweep(file, source, carrying, exemptions, report).judge();
  }
  return report;
}
