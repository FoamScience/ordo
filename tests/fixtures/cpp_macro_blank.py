"""Writes cpp_macro_blank.json beside it: the pattern and the cases ordo src/cpp_macro.rs and
anagnosis units/cpp_macros.py both check `blank` against, each implementation asserting its
patterns equal the json's. The same file lives in both repos: after a change, regenerate in
anagnosis and copy this script and the json to ordo.

Each expectation is written by hand per case, from the rule, not from running either
implementation: a hand-written case marks each macro to blank with «», and a generated case
puts one macro declaration where the rule blanks it, or where it never does (a comment, a
string, a raw string, a char literal, a directive, after an identifier byte, `:` or a
non-ASCII byte). Some cases pin a quirk of the pattern rather than a wish, each saying so.

    python3 tests/fixtures/cpp_macro_blank.py          # rewrite the json
    python3 tests/fixtures/cpp_macro_blank.py --check  # exit 1 when the json is stale
"""

import importlib.util
import json
import sys
from pathlib import Path

# The patterns come from anagnosis units/cpp_macros.py, their one source. ordo has no such module:
# its copy of this script takes them from the json it sits beside, the copy written in anagnosis.
MODULE = Path(__file__).parents[2] / "src" / "anagnosis" / "units" / "cpp_macros.py"
FIXTURE = Path(__file__).with_suffix(".json")


def patterns() -> dict[str, str]:
    if not MODULE.exists():
        stored = json.loads(FIXTURE.read_text(encoding="utf-8"))
        return {k: stored[k] for k in ("pattern", "types", "declarator", "class_head", "head_tail")}
    spec = importlib.util.spec_from_file_location("cpp_macros", MODULE)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return {
        "pattern": module._CPP_MACRO.pattern.decode(),
        "types": module._TYPES.pattern.decode(),
        "declarator": module._DECLARATOR.pattern.decode(),
        "class_head": module._CLASS_HEAD.pattern.decode(),
        "head_tail": module._HEAD_TAIL.pattern.decode(),
    }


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
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(size_t n): a(n) {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(std::size_t n) noexcept : a(n), b{n} {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» explicit Foo(int n)\n  : a(n) {}\n};",
    "«KOKKOS_FUNCTION» double eps(T)",
    "«KOKKOS_INLINE_FUNCTION» unsigned long long h() { return 0; }",
    "«KOKKOS_FUNCTION» static constexpr int n = 3;",
    "«KOKKOS_FUNCTION» bool operator==(const Foo& o) const",
    "«KOKKOS_FUNCTION» const char* name()",
    "«KOKKOS_FUNCTION» void f(int a)",
    # a macro before an unqualified type: not when that type is spelled like a macro, is a
    # keyword or starts with `__`, nor when the macro is a type the file declares
    "«KOKKOS_FUNCTION» size_t f() const { return 1; }",
    "«KOKKOS_INLINE_FUNCTION» Scalar dot(const Vec& a) const",
    "«KOKKOS_FUNCTION» Foo<int> f()",
    "«KOKKOS_FUNCTION» decltype(auto) f()",
    "«KOKKOS_FUNCTION» decltype(a(b)) f()",
    "«KOKKOS_FUNCTION» static constexpr Scalar eps()",
    "«KOKKOS_FUNCTION» Scalar& operator()(int i) const",
    "«KOKKOS_FUNCTION» Foo& operator=(const Foo&) = default;",
    "«KOKKOS_FUNCTION» T f(T a)",
    "«KOKKOS_FUNCTION» ::size_t f() const { return 1; }",
    "«KOKKOS_FUNCTION» Scalar const* p()",
    "«Q_INVOKABLE» QString name() const;",
    "«MY_MACRO» Foo x;",
    "using Scalar = double;\n«KOKKOS_FUNCTION» Scalar f()",
    "struct A {\n  «KOKKOS_FUNCTION» size_t f() const { return 1; }\n  «KOKKOS_FUNCTION» Scalar g();\n};",
    "struct POINT p;",
    "POINT p;",
    "HANDLE h = 0;",
    "CONST CHAR* p;",
    "LRESULT CALLBACK WndProc(HWND h);",
    "BOOL APIENTRY DllMain(HMODULE h)",
    "BOOL __stdcall DllMain(void* h)",
    "struct POINT { int x; };\nPOINT near pt;",
    "typedef struct node NODE;\nNODE far *head;",
    "enum COLOR { RED };\nCOLOR far c;",
    "typedef struct { int x; } VEC;\nVEC far v;",
    "using REAL = double;\nREAL far r;",
    "MACRO_BEGIN namespace foo {",
    "FOO operator new(size_t n)",
    "FOO Bar const;",
    "FOO return x;",
    # a qualifier after a type is no type, declared or not
    "DWORD const n = 3;",
    "HANDLE const h = 0;",
    "FILE const *f;",
    'LPCSTR const s = "";',
    "UINT const n = 3;",
    "void f() { SIZE const sz = 1; }",
    "static DWORD const n;",
    "static DWORD const n = 3;",
    "BOOL const b = true;",
    "DWORD volatile x;",
    "struct POINT const p;",
    "DWORD far *p;",
    "HANDLE restrict p;",
    "DWORD final x;",
    "ID typename x;",
    "UINT8 a unsigned;",
    # a typedef of a struct with a body declares the names after its `}`
    "typedef struct node { int x; } *PNODE;\nPNODE list_t p;",
    "typedef struct { int x; } VEC, *PVEC;\nVEC list_t v;",
    "typedef struct { int x; } NODE, *PNODE;\nPNODE list_t p;",
    "typedef struct { int x; } A_T, B_T[4], *C_T;\nB_T list_t b;\nC_T list_t c;",
    # a template argument list ends at its `>`, so the macro after `f(` is found
    "«AB» Foo<A> f(«CD» std::size_t n, Bar<B> g)",
    # each segment of a qualified type may take one
    "«KOKKOS_FUNCTION» Foo<T>::type f();",
    "«KOKKOS_FUNCTION» View<double*>::size_type f();",
    "«KOKKOS_FUNCTION» Foo<std::vector<int>>::iterator f();",
    "«KOKKOS_FUNCTION» typename Foo<T>::type f();",
    "struct S { «KOKKOS_FUNCTION» [[nodiscard]] Foo f(); };",
    "«KOKKOS_FUNCTION» [[nodiscard]] std::size_t f();",
    # known limitation: a `<...>` nests one level deep
    "KOKKOS_FUNCTION Foo<A<B<C>>>::type f();",
    # constructors and destructors defined out of their class, conversion operators
    "«KOKKOS_FUNCTION» Foo::Foo() {}",
    "«KOKKOS_FUNCTION» Foo<T>::Foo(int n) : a(n) {}",
    "«KOKKOS_FUNCTION» Foo<T>::~Foo() {}",
    "template <class T> «KOKKOS_INLINE_FUNCTION» Foo<T>::Foo() {}",
    "KOKKOS_FUNCTION Foo::bar() {}",
    "KOKKOS_FUNCTION ns::Foo::Foo() {}",
    "struct S { «KOKKOS_FUNCTION» operator Foo() const; };",
    "«KOKKOS_FUNCTION» explicit operator bool() const",
    "«KOKKOS_FUNCTION» operator const char*() const",
    "«KOKKOS_FUNCTION» operator std::size_t() const",
    "FOO operator delete(void* p)",
    # a statement is no constructor: not outside the body of a class of its name
    "struct Foo{};\nLOG Foo(x);",
    "struct Foo{};\nRETURN Foo(x);",
    "struct Foo { void g() { LOG Foo(x); } };",
    "namespace Foo { KOKKOS_FUNCTION Foo() {} }",
    "struct Foo { struct Bar { KOKKOS_FUNCTION Foo() {} }; };",
    "struct Foo { struct Bar {}; «KOKKOS_FUNCTION» Foo() {} };",
    "struct A\n#ifdef X\n: B\n#endif\n{ «KOKKOS_FUNCTION» A() {} };",
    "class API Foo final {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    # known limitation: a class named through its enclosing one is no class of that name
    "template<class T> class Foo<T>::Bar { KOKKOS_FUNCTION Bar(); };",
    # a macro before a plain constructor: only of a type the file declares, where a declaration
    # starts, with a body, `;` or `= default`/`= delete` after its parentheses
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int n) { x = n; }\n};",
    "struct Foo {\n  «KOKKOS_DEFAULTED_FUNCTION» Foo() = default;\n};",
    "class Foo {\npublic:\n  «KOKKOS_FUNCTION» Foo(const Foo&) noexcept;\n};",
    "template <class T> struct Foo<T*> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "class API Foo final : public B {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo { int x; «KOKKOS_FUNCTION» Foo(int n) = delete; };",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo();\n};",
    "struct Foo;\nint x; KOKKOS_FUNCTION Foo(int n) = delete;",
    "BOOL OnInit() {}",
    "struct A {};\nHRESULT Init() { return 0; }",
    "struct Foo {};\nint x = FOO Foo() {}",
    "struct Foo {};\nFOO Foo(3) + 1;",
    # a function whose head names a class is no class body
    "struct Foo {};\nvoid g(struct Foo* p) { LOG Foo(x); }",
    "template <class Foo> Foo f() { LOG Foo(x); }",
    "struct Foo {};\nstruct Foo* make() { LOG Foo(x); }",
    "struct Foo {};\nstruct Foo x = { LOG Foo(x); }",
    "struct Foo : Bar<int> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    # a class head ends at its bases: a directive or a `:` past them leaves no class body, and no
    # class named after `->` has one
    "struct Foo\n#define X 1\nvoid f() { LOG Foo(x); }",
    "struct Foo : Bar\n#define X 1\nvoid f() { LOG Foo(x); }",
    "struct Foo : Bar x::f() { LOG Foo(x); }",
    "struct Foo;\nauto f() -> struct Foo { LOG Foo(x); }",
    "struct Foo;\nauto f()->struct Foo { LOG Foo(x); }",
    "struct Foo : public A, private ::ns::B<C<D>>, virtual protected E<T>::F...\n#if X \\\n  && Y\n, public G\n#endif\n{ «KOKKOS_FUNCTION» Foo() {} };",
    # a base is any name, macro call or `decltype(...)` with balanced brackets in it
    "struct Foo : public MACRO(Bar) {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "template <class T, class U> struct Foo : Bar<T>::template X<U> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : decltype(auto) {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : decltype(x)::type {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : Bar<1<<2> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : Bar<(f(1))> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : Bar<f(g(1))> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "template <class T> struct Foo : std::enable_if_t<(sizeof(T) > 4)> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "template <class T> struct Foo<T, std::enable_if_t<(sizeof(T) > 4)>> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : std::is_same<decltype(f(x)),int> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : Bar<a[2]>, Baz<(a > b)> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : Bar<x->y> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    # not two names in a row, a close without its open, a base left open or no base after a `:`
    "struct Foo : Bar<T> f() { LOG Foo(x); }",
    "struct Foo : Bar) { LOG Foo(x); }",
    "struct Foo : Bar<(T> { LOG Foo(x); }",
    "struct Foo : Bar<T { LOG Foo(x); }",
    "struct Foo : { LOG Foo(x); }",
    "struct Foo : public { LOG Foo(x); }",
    "struct Foo : Bar * { LOG Foo(x); }",
    # a directive runs to its line break or the `{`
    "struct Foo : public B\n#if X\n{ «KOKKOS_FUNCTION» Foo() {} };",
    "struct Foo : public B\r\n#if X\r\n{ «KOKKOS_FUNCTION» Foo() {} };",
    "struct Foo\n#define LBRACE {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : B\n#if X \\\n{\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo\n#ifdef X\n  : public A\n#else\n  : public B\n#endif\n{ «KOKKOS_FUNCTION» Foo() {} };",
    "template <class T>\nstruct Foo final : public std::vector<T>\n{\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    # a class head of any length opens its body: a long comment, `#if` ladder or base list
    "struct Foo : public A /*" + " x" * 2500 + " */, public B {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo\n#if V0\n" + "".join(f"#elif V{i}\n" for i in range(1, 600)) + "#endif\n{\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : public A0" + "".join(f", public A{i}" for i in range(1, 500)) + " {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    # attributes before a class name, and a class named like a macro and final
    "struct alignas(16) Foo {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct alignas(alignof(T)) Foo {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct __attribute__((aligned(16))) Foo {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "class __declspec(align(16)) Foo {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct [[nodiscard]] alignas(8) API Foo final {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct FOO final {\n  «KOKKOS_FUNCTION» FOO() {}\n};",
    "class Foo final {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct alignas(16) NODE { int x; };\nNODE list_t p;",
    # attributes and macros after a class name, before or after `final`
    "struct Foo __attribute__((packed)) {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo [[deprecated]] {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "class Foo FINAL {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "class Foo final FOO_ALIGN(8) : public B {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct NODE __attribute__((packed)) { int x; };\nNODE list_t p;",
    # known limitation: of two all-caps words after `struct` the first reads as an export macro
    "struct NODE FINAL { int x; };\n«NODE» list_t p;",
    # template arguments of a class head and its bases nest to any depth
    "template <class T> struct Foo<A<B<T>>> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "template <class T> struct Foo<std::vector<std::pair<int,T>>> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "template <class T> struct Foo<A<B<C<T>>>> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "template <class T> struct Foo<A<B<C<D<T>>>>> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "template <class T> struct Foo<A<B<C<D<E<F<G<T>>>>>>>> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo : A<B<C<D<E<F<G<int>>>>>>> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "template <class T> struct Foo<A<B<C<D<E<F<G<H<I<T>>>>>>>>>> {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    # one lowercase word, last after the name and before a `{` or `:`, is a macro too, and takes no
    # parentheses
    "struct Foo lowermacro {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo FOO_ALIGN(8) final lowermacro : public B {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo lowermacro FOO_ALIGN(8) {\n  KOKKOS_FUNCTION Foo() {}\n};",
    "struct Foo a b {\n  KOKKOS_FUNCTION Foo() {}\n};",
    "struct Foo;\nstruct Foo make() { LOG Foo(x); }",
    "struct Foo;\nstruct Foo make(int a) const { LOG Foo(x); }",
    "struct My_T x;\n«My_T» list_t p;",
    "struct My_T x {};\nMy_T list_t p;",
    "struct My_T x : B {};\nMy_T list_t p;",
    # intended: so a variable with a brace initializer reads as a class body; it holds no
    # constructor to blank
    "struct Foo x {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    # a run of capitals that is no macro list ends the match without trying its splits
    "struct Foo " + "A" * 200 + " x {\n  «KOKKOS_FUNCTION» Foo() {}\n};",
    "struct Foo " + "A" * 200 + " x y {\n  KOKKOS_FUNCTION Foo() {}\n};",
    "struct Foo " + "A" * 200 + " x() {\n  KOKKOS_FUNCTION Foo() {}\n};",
    "struct Foo " + "A" * 200 + " x;\nFoo list_t p;",
    "struct FOO final { int x; };\nFOO list_t p;",
    # what may follow a plain constructor's parameters
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int n) volatile {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int) requires true;\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo() try {} catch (...) {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int n) KOKKOS_NOEXCEPT {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int a = {}) {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int a = {1, 2}) noexcept(true) {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int n) noexcept(false) : a(n) {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int n) KOKKOS_NOEXCEPT : a(n) {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int n) GUARDED_BY(m) {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int n) NOEXCEPT_IF(x) : a(n) {}\n};",
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int a = (b ? 1 : 2)) {}\n};",
    "struct Foo {};\nLOG Foo(x) KOKKOS_NOEXCEPT;",
    # a statement in a class body: a macro after the parentheses only before a body or an
    # initializer list, a `requires` only before its constraint
    "struct Foo {\n  LOG Foo(x) requires;\n};",
    "struct Foo {\n  DECLARE Foo(int) CONST;\n};",
    # known limitation: so a declaration with a macro there is not blanked
    "struct Foo {\n  KOKKOS_FUNCTION Foo(int n) KOKKOS_NOEXCEPT;\n};",
    # a ref-qualifier or a trailing return type is ill-formed on a constructor: what has one is none
    "struct Foo {\n  KOKKOS_FUNCTION Foo() & {}\n};",
    "struct Foo {\n  KOKKOS_FUNCTION Foo() -> Foo {}\n};",
    "struct Foo {\n  KOKKOS_FUNCTION Foo(int) & {}\n};",
    "struct Foo {\n  KOKKOS_FUNCTION Foo(int) && noexcept {}\n};",
    "struct Foo {\n  KOKKOS_FUNCTION Foo(int) -> int {}\n};",
    "struct Foo {\n  KOKKOS_FUNCTION Foo(int n) -> Foo : a(n) {}\n};",
    "struct Foo {\n  DECLARE Foo(int) -> A {}\n};",
    # intended: a statement cannot stand in a class body, so a member of the class's name with a
    # body is its constructor whatever macros stand around it; without a body (`;`) a macro after
    # the parentheses keeps it from being one, and `= 0;` is no constructor's
    "struct Foo {\n  «DECLARE» Foo(int) CONST {}\n};",
    "struct Foo {\n  DECLARE Foo(int) = 0;\n};",
    "struct Foo { KOKKOS Foo(int a) " + "A" * 200 + " x; };",
    # a function-try-block before an initializer list
    "struct Foo {\n  «KOKKOS_FUNCTION» Foo(int a) try : a(1) {} catch (...) {}\n};",
    "struct Foo { void g() { LOG Foo(x) requires; } };",
    # known limitation: a class head `#ifdef` splits opens two bodies, so the class reads as open
    # past its end
    "#ifdef X\nclass Foo : public B {\n#else\nclass Foo : public C {\n#endif\n};\n«LOG» Foo(x);",
    # intended: an all-caps word before a builtin type is a macro in practice; `CONST` is one in
    # the Win32 headers, so blanking it leaves `int x`, the same declaration less its const
    "«CONST» int x;",
    "«EXPORT» int f()",
    "«GLOBAL_X» int y;",
    "«MODE_X» unsigned v;",
    # a constructor with an initializer list only where a declaration starts in the body of a
    # class of its name
    "struct A {\npublic: «FOO» A(int n): a(n) {}\n};",
    "struct A { «FOO» A(int n): a(n) {} };",
    "struct A {\n  template <class T> «FOO» A(T n) : a(n) {}\n};",
    "struct A {\n  template <class T, class U = std::vector<T>> «FOO» A(T n) : a(n) {}\n};",
    "struct A { int x;\n  «FOO» A(int n): a(n) {} };",
    "KOKKOS_FUNCTION Foo(size_t n): a(n) {}",
    "struct A {};\nFOO A(int n): a(n) {}",
    "{ FOO A(int n): a(n) {}",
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
    ("KOKKOS_FUNCTION", " double eps(T)"),
    ("KOKKOS_FUNCTION", " unsigned long long h()"),
    ("KOKKOS_FUNCTION", " const int* p()"),
    ("UINT", " std::size_t x"),
    ("AB", " ::std::x*y"),
    ("A1", " std::x<y>::z::w *v"),
    ("MyKokkos_FUNCTION", " std::size_t f()"),
    ("GEO_API", " void f()"),
    ("KOKKOS_FUNCTION", " size_t f() const { return 1; }"),
    ("KOKKOS_INLINE_FUNCTION", " Scalar dot(Vec a)"),
    ("KOKKOS_FUNCTION", " Foo<int> f()"),
    ("KOKKOS_FUNCTION", " decltype(auto) f()"),
    ("KOKKOS_FUNCTION", " Foo<T>::type f()"),
    ("KOKKOS_FUNCTION", " ::Foo f()"),
    ("KOKKOS_FUNCTION", " [[nodiscard]] Foo f()"),
    ("KOKKOS_FUNCTION", " Foo::Foo() {}"),
    ("KOKKOS_FUNCTION", " operator Foo() const;"),
]

# constructors of A the rule blanks in the body of A
CTORS = [
    ("KOKKOS_FUNCTION", " A(size_t n): a(n) {}"),
    ("KOKKOS_FUNCTION", " A(int n) noexcept : a(n) {}"),
    ("KOKKOS_FUNCTION", " A() {}"),
    ("KOKKOS_DEFAULTED_FUNCTION", " A(const A&) = default;"),
    ("KOKKOS_FUNCTION", " explicit A(int n);"),
]
# the bodies of A
CLASS_A = [
    ("struct A {\n  ", "\n};\n"),
    ("class A : public B {\npublic:\n  ", "\n};"),
    ("template <class T> struct A<T*> {\n  ", "\n};"),
    ("class API A final {\n  ", "\n};"),
    ("struct A { int x; ", " };"),
    ("struct [[nodiscard]] A {\n  ", "\n};"),
]
# where the same constructor is no constructor of A
NOT_CLASS_A = [
    ("", ""),
    ("struct A;\n", ""),
    ("struct B {\n  ", "\n};\n"),
    ("struct A {};\n", ""),
    ("struct A { void f() { ", " } };"),
    ("namespace A { ", " }"),
    ("struct A { struct B { ", " }; };"),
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
    for macro, rest in CTORS:
        for before, after in CLASS_A:
            out.append(marked(f"{before}«{macro}»{rest}{after}"))
        for before, after in NOT_CLASS_A:
            out.append(marked(f"{before}{macro}{rest}{after}"))
    return out


def build() -> str:
    seen: dict[str, str | None] = {}
    for case in [marked(c) for c in CASES] + generated():
        assert seen.setdefault(case["source"], case["blanked"]) == case["blanked"], case["source"]
    cases = [{"source": s, "blanked": b} for s, b in seen.items()]
    return json.dumps({**patterns(), "cases": cases}, indent=0, ensure_ascii=False) + "\n"


def main() -> None:
    path = FIXTURE
    text = build()
    if "--check" in sys.argv:
        sys.exit(0 if path.read_text(encoding="utf-8") == text else f"{path} is stale: run {__file__}")
    path.write_text(text, encoding="utf-8")
    cases = json.loads(text)["cases"]
    print(f"{path}: {len(cases)} cases, {sum(c['blanked'] is not None for c in cases)} blanked")


if __name__ == "__main__":
    main()
