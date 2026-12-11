"""Writes cpp_macro_blank.json beside it: the pattern and the cases ordo src/cpp_macro.rs and
anagnosis units/cpp_macros.py both check `blank` against, each implementation asserting its
pattern equals `PATTERN`. The same file lives in both repos: after a change, regenerate and
copy this script and the json to both.

Each expectation is written by hand per case, from the rule, not from running either
implementation: a hand-written case marks each macro to blank with «», and a generated case
puts one macro declaration where the rule blanks it, or where it never does (a comment, a
string, a raw string, a char literal, a directive, after an identifier byte, `:` or a
non-ASCII byte). Some cases pin a quirk of the pattern rather than a wish, each saying so.

    python3 tests/fixtures/cpp_macro_blank.py          # rewrite the json
    python3 tests/fixtures/cpp_macro_blank.py --check  # exit 1 when the json is stale
"""

import json
import sys
from pathlib import Path

# the macro pattern both implementations compile, ordo behind the (?-u) byte-mode flag
PATTERN = (
    r"([A-Z][A-Z0-9_]{1,63}|[A-Z][A-Za-z0-9_]{0,62}_[A-Z0-9_]{0,62}[A-Z0-9])[ \t\r\n]+"
    r"(?:(?:static|inline|constexpr|consteval|constinit|const|volatile|virtual|explicit|friend|extern|mutable|typename|__host__|__device__|__forceinline__)[ \t\r\n]+)*"
    r"(?:(?:(?:::)?[A-Za-z_][A-Za-z0-9_]*(?:[ \t\r\n]*::[ \t\r\n]*([A-Za-z_][A-Za-z0-9_]*))+"
    r"(?:[ \t\r\n]*<[^;{}]{0,256}>(?:[ \t\r\n]*::[ \t\r\n]*([A-Za-z_][A-Za-z0-9_]*))*)?"
    r"|(?:(?:signed|unsigned|short|long)[ \t\r\n]+)*(?:void|bool|char|char8_t|char16_t|char32_t|wchar_t|short|int|long|float|double|auto|signed|unsigned))"
    r"(?:[ \t\r\n*&]+(?:const|volatile))*[ \t\r\n*&]+([A-Za-z_][A-Za-z0-9_]*)"
    r"|~[ \t\r\n]*[A-Za-z_][A-Za-z0-9_]*[ \t\r\n]*\("
    r"|([A-Za-z_][A-Za-z0-9_]*)[ \t\r\n]*\([^;{}?]{0,256}?\)[ \t\r\n]*(?:noexcept[ \t\r\n]*)?:[ \t\r\n]*[A-Za-z_])"
)

# hand-written: «» marks the macros to blank, a case without « blanks nothing
CASES = [
    "  [[nodiscard]] «KOKKOS_FUNCTION» std::size_t f() const {}",
    "«KOKKOS_INLINE_FUNCTION» std::uint64_t g()",
    "«KOKKOS_FUNCTION»\nstd::size_t f()",
    "template <class T> «KOKKOS_INLINE_FUNCTION» std::vector<T> tk(T a)",
    "«KOKKOS_INLINE_FUNCTION» std::uint64_t G<T>::key2()",
    "static «KOKKOS_INLINE_FUNCTION» ::std::size_t* p()",
    "«KOKKOS_FUNCTION» static std::size_t f(){}",
    "«KOKKOS_FUNCTION» constexpr std::size_t f() const { return 1; }",
    "«KOKKOS_FUNCTION» virtual std::size_t f() const;",
    "«KOKKOS_FUNCTION» __host__ std::size_t f() const { return 1; }",
    "«KOKKOS_FUNCTION» std::enable_if_t<(N>0), int> f()",
    "«KOKKOS_FUNCTION» typename T::value_type f()",
    "template<class T> «KOKKOS_FUNCTION» static std::size_t f()",
    "«KOKKOS_FUNCTION» std::function<void(int)> G<T>::key()",
    "«KOKKOS_FUNCTION» std::array<int,3>::iterator f() { return 1; }",
    "«KOKKOS_FUNCTION» Kokkos::View<int*> f() const { return 1; }",
    "«K1» std::size_t f() const { return 1; }",
    "«KOKKOS_FUNCTION» std::string::size_type f() const { return 1; }",
    "mutable «KOKKOS_FUNCTION» std::size_t f() const { return 1; }",
    "f(«UINT» std::size_t n)",
    "«CONSTEXPR» std::size_t n",
    # \u00a0 is a no-break space, \u00c4 an Ä, \u00c9 an É, \u4e2d a 中: non-ASCII in UTF-8
    "\u00a0#define AA «BB» std::x y",
    "«AB» std::vector<int,\n std::map<a,b>> x",
    "«A1» std::x y",
    "«AB» ::std::x*y",
    "«AB»  std :: x & y",
    "«AB»\tstd::x\ty",
    "«AB» std::x<a\n>\n\n* y",
    "«AB» std::x yy «AB2» std::z w",
    "«AB» std::x<y>::z::w *v",
    "«AB» static typename T::x y",
    "«" + "A" * 64 + "» std::x y",
    "«AB» std::x<" + "a" * 256 + "> y",
    "«KOKKOS_FUNCTION» std::size_t const& f()",
    "«KOKKOS_FUNCTION» std::size_t operator()(int)",
    "x \\\n  «BB» std::x y",
    # a macro before a destructor, an init-list constructor or an unqualified type
    "«KOKKOS_FUNCTION» ~Foo() {}",
    "«KOKKOS_FUNCTION» virtual ~Foo() {}",
    "«KOKKOS_FUNCTION» ~ Foo ()",
    "«KOKKOS_FUNCTION» Foo(size_t n): a(n) {}",
    "«KOKKOS_FUNCTION» Foo(std::size_t n) noexcept : a(n), b{n} {}",
    "«KOKKOS_FUNCTION» explicit Foo(int n)\n  : a(n) {}",
    "«KOKKOS_FUNCTION» double eps(T)",
    "«KOKKOS_INLINE_FUNCTION» unsigned long long h() { return 0; }",
    "«KOKKOS_FUNCTION» static constexpr int n = 3;",
    "«KOKKOS_FUNCTION» bool operator==(const Foo& o) const",
    "«KOKKOS_FUNCTION» const char* name()",
    "«KOKKOS_FUNCTION» void f(int a)",
    # intended: an all-caps word before a builtin type is a macro in practice
    "«EXPORT» int f()",
    "«GLOBAL_X» int y;",
    "«MODE_X» unsigned v;",
    # a constructor with an initializer list only where a declaration starts
    "public: «FOO» A(int n): a(n) {}",
    "{ «FOO» A(int n): a(n) {}",
    "template <class T> «FOO» A(T n) : a(n) {}",
    "template <class T, class U = std::vector<T>> «FOO» A(T n) : a(n) {}",
    "int x;\n  «FOO» A(int n): a(n) {}",
    # mixed case: a lowercase letter only before an `_` and upper case to the end
    "«MyKokkos_FUNCTION» std::size_t f()",
    "«MyType_T» double d;",
    "«Kokkos_FUNCTION» std::size_t f()",
    "«My_lib_API» double f()",
    # comments are blanks between the macro and its declaration, and hide a match
    "«KOKKOS_FUNCTION» // returns n\nstd::size_t f()",
    "«KOKKOS_FUNCTION» /* n */ std::size_t f()",
    "/*x*/«KOKKOS_FUNCTION» std::size_t f()",
    "// AB x::y\n«KOKKOS_FUNCTION» std::size_t f()",
    # literals end where C++ ends them
    'auto s = "a \\" b"; «AB» std::x y',
    'auto s = "\\\\"; «AB» std::x y',
    "char q = '\\''; «AB» std::x y",
    "int n = 1'0; «AB» std::x y; char c = 'x';",
    "auto n = 0x1'F'u; «AB» std::x y; char c = 'x';",
    'auto s = "unterminated\n«AB» std::x y',
    'auto s = u8"a"; «AB» std::x y',
    'auto s = xR"(a)"; «AB» std::x y',
    'auto s = R"ab(x)a" )ab"; «AB» std::x y',
    'auto s = R" (x)"; «AB» std::x y',
    # never blanked
    "BOOL CMyClass::OnInit() {}",
    "FOO_T ns::Foo::count = 0;",
    "#define MY_DECL std::size_t n",
    "enum E { RED_A, GREEN_B };",
    "MAX_SIZE(std::size_t n);",
    "T std::size_t f()",
    "myKOKKOS std::size_t f()",
    "MyMac std::size_t f()",
    "Kokkos_func std::size_t f()",
    "KOKKOS_FUNCTION(a) std::size_t f() const { return 1; }",
    "KOKKOS_FUNCTION ::size_t f() const { return 1; }",
    "explicit KOKKOS_FUNCTION Foo(std::size_t n) {}",
    "KOKKOS_FUNCTION Foo(int n) {}",
    "KOKKOS_FUNCTION Foo(int n) :: x",
    "x = c ? AB f(a) ? g : h(b);",
    "case X: FOO bar(x): int y;",
    "x = c > FOO g(a) : b;",
    "a<b> FOO f(a): b;",
    "mytemplate <class T> FOO A(T n) : a(n) {}",
    "x = c ? FOO f(a) : g;",
    "x = c ?\n  FOO f(a) : g;",
    "case\nFOO f(a): b;",
    "a::b: FOO f(a): b;",
    'f("x" FOO f(a): b);',
    # `~` then no name: `~~Foo` is no destructor
    "KOKKOS_FUNCTION ~~Foo()",
    # known limitation: a `?` in the parentheses (`n = c ? 1 : 2`) hides an initializer list
    "KOKKOS_FUNCTION Foo(int n = c ? 1 : 2) : a(n) {}",
    "  # define M X std::size_t n",
    "\x0c#define AA BB std::x y",
    "\x0b#define AA BB std::x y",
    "\r#define AA BB std::x y",
    "#define AA \\\n  BB std::x y",
    "#define AA \\\r\n  BB std::x y",
    "#define A \\\n B \\\n  KOKKOS_FUNCTION std::size_t f()",
    # a comment before the `#` still leaves a directive, and one ending in `\\` continues it
    "/* c */ #define M KOKKOS_FUNCTION std::size_t f",
    "#define A // c \\\n KOKKOS_FUNCTION std::size_t f()",
    "\n\r#define AA BB std::x y",
    "\t#define AA BB std::x y",
    "ns::TYPE Foo::operator bool()",
    "KOKKOS_\u00c4 std::x y",
    "ABC std::x\x00y z",
    "A" * 65 + " std::x y",
    "AB std::x<" + "a" * 257 + "> y",
    "LPVOID CMy::operator new(size_t)",
    "PVOID C::operator delete(void*)",
    "UINT C::f const;",
    "UINT C::f volatile;",
    "UINT C::f noexcept;",
    "UINT C::f override;",
    "UINT C::f final;",
    "ns::T C::operator bool()",
    "AB std::x<T>::operator y",
    "/* AB std::x y */",
    '"NOTE std::x y"',
    "\u00c9KOKKOS std::size_t f()",
]

# declarations the rule blanks: the macro, then the rest
DECLS = [
    ("KOKKOS_FUNCTION", " std::size_t f() const { return 1; }"),
    ("KOKKOS_INLINE_FUNCTION", " std::uint64_t cellKeyOf(int a)"),
    ("KOKKOS_FUNCTION", "\nstd::size_t f()"),
    ("KOKKOS_FUNCTION", "\r\n  std::vector<T> tk(T a)"),
    ("KOKKOS_FUNCTION", "\tconstexpr static std::size_t f()"),
    ("KOKKOS_FUNCTION", " typename T::value_type f()"),
    ("KOKKOS_FUNCTION", " std::size_t const& f()"),
    ("KOKKOS_FUNCTION", " Kokkos::View<int*> v;"),
    ("KOKKOS_FUNCTION", " ~Foo() {}"),
    ("KOKKOS_FUNCTION", " virtual ~Foo()"),
    ("KOKKOS_FUNCTION", " Foo(size_t n): a(n) {}"),
    ("KOKKOS_FUNCTION", " Foo(int n) noexcept : a(n) {}"),
    ("KOKKOS_FUNCTION", " double eps(T)"),
    ("KOKKOS_FUNCTION", " unsigned long long h()"),
    ("KOKKOS_FUNCTION", " const int* p()"),
    ("UINT", " std::size_t x"),
    ("AB", " ::std::x*y"),
    ("A1", " std::x<y>::z::w *v"),
    ("MyKokkos_FUNCTION", " std::size_t f()"),
    ("GEO_API", " void f()"),
]

# what may stand before and after a declaration that is blanked
CODE = [
    ("", ""),
    ("struct A {\n  ", "\n};\n"),
    ("namespace n { ", " }"),
    ("template <class T> ", ""),
    ("[[nodiscard]] ", ""),
    ("int x = 0;\r\n", ""),
    ("\u00c9 = 1; ", ""),
    ("// KOKKOS_FUNCTION std::size_t f()\n", ""),
    ("// a \\\nb\n", ""),
    ("/* AB std::x y\n */ ", "/* AB std::x y */"),
    ('const char* s = "AB std::x y";\n', ' "UINT std::x y"'),
    ('auto s = R"x(AB std::x y)x"; ', ""),
    ('auto s = u8R"(\nAB std::x y\n)"; ', ""),
    ("int n = 1'0; ", " char c = 'x';"),
    ("char c = '\"'; ", ' "AB std::x y"'),
    ("#define M(x) x\n", "\n#define N AB std::x y"),
]

# where the same declaration is never blanked
NEVER = [
    ("// ", ""),
    ("// a \\\n", ""),
    ("// a \\\r\n", ""),
    ("/* ", " */"),
    ("/* ", ""),
    ('"', '"'),
    ('"a \\" ', '"'),
    ('u8"', '"'),
    ("'", "'"),
    ('R"(', ')"'),
    ('R"x(a " ', ' " b)x"'),
    ('R"(\n', '\n)"'),
    ('LR"--(', ')--"'),
    ('u8R"(', ")"),
    ("#define M ", ""),
    ("#define M \\\n ", ""),
    ("  #  if 0 && ", ""),
    ("x", ""),
    ("_", ""),
    ("9", ""),
    (":", ""),
    # non-ASCII bytes: É, a no-break space, 中
    ("\u00c9", ""),
    ("\u00a0", ""),
    ("\u4e2d", ""),
]

# spellings that are no macro
NOT_MACROS = ["T", "MyMac", "myKOKKOS_F", "kOKKOS", "Foo_bar", "A" * 65]


def marked(case: str) -> dict:
    if "«" not in case:
        return {"source": case, "blanked": None}
    source, blanked, rest = "", "", case
    while "«" in rest:
        before, rest = rest.split("«", 1)
        macro, rest = rest.split("»", 1)
        source += before + macro
        blanked += before + " " * len(macro)
    return {"source": source + rest, "blanked": blanked + rest}


def generated() -> list[dict]:
    out = []
    for macro, rest in DECLS:
        for before, after in CODE:
            out.append(marked(f"{before}«{macro}»{rest}{after}"))
        for before, after in NEVER:
            out.append(marked(f"{before}{macro}{rest}{after}"))
        for other in NOT_MACROS:
            out.append(marked(f"{other}{rest}"))
    return out


def build() -> str:
    seen: dict[str, str | None] = {}
    for case in [marked(c) for c in CASES] + generated():
        assert seen.setdefault(case["source"], case["blanked"]) == case["blanked"], case["source"]
    cases = [{"source": s, "blanked": b} for s, b in seen.items()]
    return json.dumps({"pattern": PATTERN, "cases": cases}, indent=0, ensure_ascii=False) + "\n"


def main() -> None:
    path = Path(__file__).with_suffix(".json")
    text = build()
    if "--check" in sys.argv:
        sys.exit(0 if path.read_text(encoding="utf-8") == text else f"{path} is stale: run {__file__}")
    path.write_text(text, encoding="utf-8")
    cases = json.loads(text)["cases"]
    print(f"{path}: {len(cases)} cases, {sum(c['blanked'] is not None for c in cases)} blanked")


if __name__ == "__main__":
    main()
