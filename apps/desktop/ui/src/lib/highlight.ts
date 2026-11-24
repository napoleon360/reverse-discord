export type CodeLanguage =
  | "rust"
  | "ts"
  | "js"
  | "python"
  | "html"
  | "css"
  | "json"
  | "sql"
  | "bash"
  | "c"
  | "cpp"
  | "markdown";

export type TokenKind =
  | "plain"
  | "keyword"
  | "string"
  | "number"
  | "comment"
  | "function"
  | "type"
  | "operator"
  | "punctuation"
  | "tag"
  | "attr"
  | "property"
  | "builtin"
  | "meta"
  | "variable"
  | "heading";

export type CodeToken = { kind: TokenKind; text: string };

type Rule = { pattern: RegExp; kind: TokenKind | "word"; lineStart?: boolean; after?: RegExp };

type Grammar = {
  rules: Rule[];
  keywords: ReadonlySet<string>;
  builtins: ReadonlySet<string>;
  caseless?: boolean;
  calls?: boolean;
  types?: boolean;
};

export const LANGUAGE_ALIASES: Readonly<Record<string, CodeLanguage>> = {
  rust: "rust",
  rs: "rust",
  ts: "ts",
  typescript: "ts",
  tsx: "ts",
  mts: "ts",
  js: "js",
  javascript: "js",
  jsx: "js",
  mjs: "js",
  cjs: "js",
  node: "js",
  python: "python",
  py: "python",
  python3: "python",
  html: "html",
  htm: "html",
  xml: "html",
  svg: "html",
  svelte: "html",
  vue: "html",
  css: "css",
  scss: "css",
  less: "css",
  json: "json",
  jsonc: "json",
  json5: "json",
  sql: "sql",
  sqlite: "sql",
  postgres: "sql",
  postgresql: "sql",
  mysql: "sql",
  bash: "bash",
  sh: "bash",
  shell: "bash",
  zsh: "bash",
  console: "bash",
  c: "c",
  h: "c",
  cpp: "cpp",
  "c++": "cpp",
  cc: "cpp",
  cxx: "cpp",
  hpp: "cpp",
  hh: "cpp",
  markdown: "markdown",
  md: "markdown",
};

export const LANGUAGE_LABELS: Readonly<Record<CodeLanguage, string>> = {
  rust: "Rust",
  ts: "TypeScript",
  js: "JavaScript",
  python: "Python",
  html: "HTML",
  css: "CSS",
  json: "JSON",
  sql: "SQL",
  bash: "Bash",
  c: "C",
  cpp: "C++",
  markdown: "Markdown",
};

const MAX_HIGHLIGHT_CHARS = 20_000;

const words = (list: string): ReadonlySet<string> => new Set(list.split(" "));

const C_COMMENTS: Rule[] = [
  { pattern: /\/\/[^\n]*/y, kind: "comment" },
  { pattern: /\/\*[\s\S]*?(?:\*\/|$)/y, kind: "comment" },
];
const DOUBLE_STRING: Rule = { pattern: /"(?:\\[\s\S]|[^"\\\n])*"?/y, kind: "string" };
const SINGLE_STRING: Rule = { pattern: /'(?:\\[\s\S]|[^'\\\n])*'?/y, kind: "string" };
const NUMBER: Rule = {
  pattern: /(?:0[xX][\da-fA-F_]+|0[bB][01_]+|0[oO][0-7_]+|\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?)[A-Za-z\d_]*/y,
  kind: "number",
};
const WORD: Rule = { pattern: /[A-Za-z_$][\w$]*/y, kind: "word" };
const OPERATOR: Rule = { pattern: /[+\-*/%=&|^!<>?:~]+/y, kind: "operator" };
const PUNCTUATION: Rule = { pattern: /[{}()[\];,.@#\\]/y, kind: "punctuation" };
const SPACE: Rule = { pattern: /\s+/y, kind: "plain" };

const JS_KEYWORDS =
  "break case catch class const continue debugger default delete do else export extends finally for from function if import in instanceof let new of return static super switch this throw try typeof var void while with yield async await get set as";
const TS_KEYWORDS = `${JS_KEYWORDS} type interface enum implements namespace declare abstract private protected public readonly keyof infer is satisfies unique module`;
const JS_BUILTINS =
  "true false null undefined NaN Infinity console window document globalThis Math JSON Promise Object Array String Number Boolean Symbol Map Set Date Error RegExp";
const TS_BUILTINS = `${JS_BUILTINS} string number boolean any unknown never void object bigint`;

const SCRIPT_RULES = (keywordsRules: Rule[]): Rule[] => [
  SPACE,
  ...C_COMMENTS,
  { pattern: /`(?:\\[\s\S]|[^`\\])*`?/y, kind: "string" },
  DOUBLE_STRING,
  SINGLE_STRING,
  ...keywordsRules,
  NUMBER,
  WORD,
  OPERATOR,
  PUNCTUATION,
];

const C_RULES: Rule[] = [
  SPACE,
  { pattern: /#[ \t]*[A-Za-z]+[^\n]*/y, kind: "meta", lineStart: true },
  ...C_COMMENTS,
  DOUBLE_STRING,
  { pattern: /'(?:\\[\s\S]|[^'\\\n])'/y, kind: "string" },
  NUMBER,
  WORD,
  OPERATOR,
  PUNCTUATION,
];

const C_KEYWORDS =
  "auto break case char const continue default do double else enum extern float for goto if inline int long register restrict return short signed sizeof static struct switch typedef union unsigned void volatile while _Bool bool";
const CPP_KEYWORDS = `${C_KEYWORDS} alignas alignof and asm catch class constexpr consteval constinit decltype delete explicit export friend mutable namespace new noexcept not operator or override final private protected public template this throw try typeid typename using virtual co_await co_return co_yield concept requires`;

const GRAMMARS: Readonly<Record<CodeLanguage, Grammar>> = {
  rust: {
    rules: [
      SPACE,
      ...C_COMMENTS,
      { pattern: /#!?\[[^\]\n]*\]?/y, kind: "meta" },
      { pattern: /b?r#*"[\s\S]*?(?:"#*|$)/y, kind: "string" },
      { pattern: /b?"(?:\\[\s\S]|[^"\\])*"?/y, kind: "string" },
      { pattern: /b?'(?:\\[\s\S]|[^'\\\n])'/y, kind: "string" },
      { pattern: /'[A-Za-z_]\w*/y, kind: "meta" },
      { pattern: /[A-Za-z_]\w*!/y, kind: "builtin" },
      NUMBER,
      WORD,
      OPERATOR,
      PUNCTUATION,
    ],
    keywords: words(
      "as async await break const continue crate dyn else enum extern fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait type unsafe use where while yield macro_rules union",
    ),
    builtins: words(
      "true false Some None Ok Err Box Vec String Option Result i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char str",
    ),
    calls: true,
    types: true,
  },
  ts: {
    rules: SCRIPT_RULES([{ pattern: /@[A-Za-z_$][\w$.]*/y, kind: "meta" }]),
    keywords: words(TS_KEYWORDS),
    builtins: words(TS_BUILTINS),
    calls: true,
    types: true,
  },
  js: {
    rules: SCRIPT_RULES([]),
    keywords: words(JS_KEYWORDS),
    builtins: words(JS_BUILTINS),
    calls: true,
    types: true,
  },
  python: {
    rules: [
      SPACE,
      { pattern: /#[^\n]*/y, kind: "comment" },
      { pattern: /[rRbBuUfF]{0,2}"""[\s\S]*?(?:"""|$)/y, kind: "string" },
      { pattern: /[rRbBuUfF]{0,2}'''[\s\S]*?(?:'''|$)/y, kind: "string" },
      { pattern: /[rRbBuUfF]{1,2}"(?:\\[\s\S]|[^"\\\n])*"?/y, kind: "string" },
      { pattern: /[rRbBuUfF]{1,2}'(?:\\[\s\S]|[^'\\\n])*'?/y, kind: "string" },
      DOUBLE_STRING,
      SINGLE_STRING,
      { pattern: /@[A-Za-z_][\w.]*/y, kind: "meta" },
      NUMBER,
      WORD,
      OPERATOR,
      PUNCTUATION,
    ],
    keywords: words(
      "and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield match case",
    ),
    builtins: words(
      "True False None self cls print len range int str float bool list dict set tuple open super isinstance enumerate zip map filter sorted sum min max type object Exception",
    ),
    calls: true,
    types: true,
  },
  c: {
    rules: C_RULES,
    keywords: words(C_KEYWORDS),
    builtins: words("NULL true false printf malloc free size_t uint8_t uint16_t uint32_t uint64_t int8_t int16_t int32_t int64_t FILE stdin stdout stderr"),
    calls: true,
    types: false,
  },
  cpp: {
    rules: C_RULES,
    keywords: words(CPP_KEYWORDS),
    builtins: words("nullptr true false NULL std string vector map unique_ptr shared_ptr size_t cout cin endl auto"),
    calls: true,
    types: true,
  },
  bash: {
    rules: [
      SPACE,
      { pattern: /#[^\n]*/y, kind: "comment", after: /(?:^|[\s;|&(])$/ },
      DOUBLE_STRING,
      { pattern: /'[^']*'?/y, kind: "string" },
      { pattern: /\$\{[^}\n]*\}?|\$\([^)\n]*\)?|\$[A-Za-z_]\w*|\$[0-9@#?*!$-]/y, kind: "variable" },
      { pattern: /--?[A-Za-z][\w-]*/y, kind: "attr", after: /(?:^|\s)$/ },
      { pattern: /\d+(?:\.\d+)?(?![\w.])/y, kind: "number" },
      { pattern: /[A-Za-z_][\w-]*(?==)/y, kind: "variable" },
      { pattern: /[A-Za-z_][\w.-]*/y, kind: "word" },
      { pattern: /[|&;<>()!=]+/y, kind: "operator" },
      { pattern: /[{}[\]\\,.:@/~*+%^-]/y, kind: "punctuation" },
    ],
    keywords: words("if then else elif fi for while until do done case esac function in return export local readonly select time break continue declare set unset source"),
    builtins: words("echo cd ls cat grep sed awk sudo apt npm npx node cargo git curl wget mkdir rm cp mv chmod chown printf read exit test true false"),
    calls: false,
    types: false,
  },
  sql: {
    rules: [
      SPACE,
      { pattern: /--[^\n]*/y, kind: "comment" },
      { pattern: /\/\*[\s\S]*?(?:\*\/|$)/y, kind: "comment" },
      { pattern: /'(?:''|[^'])*'?/y, kind: "string" },
      { pattern: /"(?:""|[^"])*"?/y, kind: "property" },
      { pattern: /[?:$@][A-Za-z_\d]*/y, kind: "variable" },
      NUMBER,
      WORD,
      { pattern: /[+\-*/%=<>!|]+/y, kind: "operator" },
      PUNCTUATION,
    ],
    keywords: words(
      "select from where insert into values update set delete create table index view trigger drop alter add column join left right inner outer full cross on as and or not null is in exists between like glob order by group having limit offset primary key foreign references default unique check case when then else end distinct union all intersect except asc desc if begin commit rollback transaction returning with recursive conflict do nothing replace pragma virtual using",
    ),
    builtins: words(
      "integer int text real blob boolean varchar char date datetime timestamp numeric true false count sum avg min max coalesce ifnull nullif length lower upper substr round abs json_each json_extract unixepoch",
    ),
    caseless: true,
    calls: true,
    types: false,
  },
  json: {
    rules: [
      SPACE,
      { pattern: /"(?:\\[\s\S]|[^"\\\n])*"(?=\s*:)/y, kind: "property" },
      DOUBLE_STRING,
      { pattern: /-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/y, kind: "number" },
      ...C_COMMENTS,
      WORD,
      { pattern: /[{}[\]:,]/y, kind: "punctuation" },
    ],
    keywords: words(""),
    builtins: words("true false null"),
    calls: false,
    types: false,
  },
  css: {
    rules: [
      SPACE,
      { pattern: /\/\*[\s\S]*?(?:\*\/|$)/y, kind: "comment" },
      DOUBLE_STRING,
      SINGLE_STRING,
      { pattern: /@[\w-]+/y, kind: "keyword" },
      { pattern: /![ \t]*important/y, kind: "keyword" },
      { pattern: /#[\da-fA-F]{3,8}(?![\w-])/y, kind: "number" },
      { pattern: /--[\w-]+/y, kind: "variable" },
      { pattern: /[A-Za-z-][\w-]*(?=\s*:(?!:)[^{};]*[;}])/y, kind: "property" },
      { pattern: /-?(?:\d+\.?\d*|\.\d+)(?:%|[a-zA-Z]+)?/y, kind: "number" },
      { pattern: /[.#][A-Za-z_-][\w-]*/y, kind: "type" },
      { pattern: /::?[A-Za-z-][\w-]*/y, kind: "meta" },
      { pattern: /[A-Za-z_-][\w-]*(?=\()/y, kind: "function" },
      { pattern: /[A-Za-z_-][\w-]*/y, kind: "tag" },
      { pattern: /[{}();,>+~*=|^$[\]]/y, kind: "punctuation" },
    ],
    keywords: words(""),
    builtins: words(""),
    calls: false,
    types: false,
  },
  html: {
    rules: [
      SPACE,
      { pattern: /<!--[\s\S]*?(?:-->|$)/y, kind: "comment" },
      { pattern: /<!DOCTYPE[^>]*>?/iy, kind: "meta" },
      { pattern: /<\/?[A-Za-z][\w:.-]*/y, kind: "tag" },
      { pattern: /\/?>/y, kind: "tag" },
      { pattern: /[A-Za-z_:@][\w:.@-]*(?=\s*=)/y, kind: "attr" },
      { pattern: /"[^"]*"?|'[^']*'?/y, kind: "string" },
      { pattern: /&(?:#\d+|#x[\da-fA-F]+|\w+);/y, kind: "builtin" },
      { pattern: /\{[^}\n]*\}?/y, kind: "variable" },
      { pattern: /[^<&{\s"']+/y, kind: "plain" },
    ],
    keywords: words(""),
    builtins: words(""),
    calls: false,
    types: false,
  },
  markdown: {
    rules: [
      { pattern: /#{1,6}[ \t][^\n]*/y, kind: "heading", lineStart: true },
      { pattern: /[ \t]*>[^\n]*/y, kind: "comment", lineStart: true },
      { pattern: /[ \t]*(?:[-*+]|\d+[.)])(?=[ \t])/y, kind: "operator", lineStart: true },
      { pattern: /```[^\n]*/y, kind: "meta", lineStart: true },
      SPACE,
      { pattern: /`[^`\n]+`/y, kind: "string" },
      { pattern: /\*\*[^*\n]+\*\*|__[^_\n]+__/y, kind: "keyword" },
      { pattern: /\*[^*\n]+\*|_[^_\n]+_/y, kind: "type" },
      { pattern: /!?\[[^\]\n]*\]\([^)\n]*\)?/y, kind: "function" },
      { pattern: /https?:\/\/[^\s)]+/y, kind: "function" },
      { pattern: /[^\s`*_![h]+|[\s\S]/y, kind: "plain" },
    ],
    keywords: words(""),
    builtins: words(""),
    calls: false,
    types: false,
  },
};

export function resolveLanguage(raw: string | null | undefined): CodeLanguage | null {
  if (typeof raw !== "string") {
    return null;
  }
  return LANGUAGE_ALIASES[raw.trim().toLowerCase()] ?? null;
}

export function languageLabel(raw: string | null | undefined): string {
  const language = resolveLanguage(raw);
  if (language !== null) {
    return LANGUAGE_LABELS[language];
  }
  const shown = typeof raw === "string" ? raw.trim() : "";
  return shown === "" ? "Texte" : shown;
}

function classify(word: string, grammar: Grammar, code: string, end: number): TokenKind {
  const key = grammar.caseless === true ? word.toLowerCase() : word;
  if (grammar.keywords.has(key)) {
    return "keyword";
  }
  if (grammar.builtins.has(key)) {
    return "builtin";
  }
  if (grammar.calls === true && /^\s*\(/.test(code.slice(end, end + 24))) {
    return "function";
  }
  if (grammar.types === true && /^[A-Z][A-Za-z0-9_]*$/.test(word) && /[a-z]/.test(word)) {
    return "type";
  }
  return "plain";
}

function push(tokens: CodeToken[], kind: TokenKind, text: string): void {
  if (text === "") {
    return;
  }
  const last = tokens[tokens.length - 1];
  if (last !== undefined && last.kind === kind) {
    last.text += text;
  } else {
    tokens.push({ kind, text });
  }
}

export function highlight(code: string, language: CodeLanguage | null): CodeToken[] {
  const tokens: CodeToken[] = [];
  if (language === null || code.length > MAX_HIGHLIGHT_CHARS) {
    push(tokens, "plain", code);
    return tokens;
  }
  const grammar = GRAMMARS[language];
  let index = 0;
  while (index < code.length) {
    const lineStart = index === 0 || code[index - 1] === "\n";
    let matched = false;
    for (const rule of grammar.rules) {
      if (rule.lineStart === true && !lineStart) {
        continue;
      }
      if (rule.after !== undefined && !rule.after.test(code.slice(Math.max(0, index - 1), index))) {
        continue;
      }
      rule.pattern.lastIndex = index;
      const found = rule.pattern.exec(code);
      if (found === null || found[0] === "") {
        continue;
      }
      const end = index + found[0].length;
      const kind = rule.kind === "word" ? classify(found[0], grammar, code, end) : rule.kind;
      push(tokens, kind, found[0]);
      index = end;
      matched = true;
      break;
    }
    if (!matched) {
      push(tokens, "plain", code[index]);
      index += 1;
    }
  }
  return tokens;
}
