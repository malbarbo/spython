//! The values of `dict` and of `set`.

use indoc::{formatdoc, indoc};

use super::{
    run, same_as_cpython, stops_at_the_int_limit, stops_at_the_named_tuple_limit,
    succeeds_as_cpython, unsupported,
};

#[test]
fn a_function_with_a_dict_and_a_set_runs() {
    same_as_cpython(
        "a_function_with_a_dict_and_a_set_runs",
        indoc! {"
            def tamanho(d: dict[str, list[int]], s: set[str], t: set[int] | None) -> int:
                if t is None:
                    return len(d) + len(s)
                return len(d) + len(s) + len(t)

            def aninhado(d: dict[str, dict[int, float]]) -> int:
                return len(d)

            def limpa(d: dict[str, int], s: set[int] | None) -> None:
                d.clear()
                if s is not None:
                    s.clear()

            print('ok')
        "},
    );
}

#[test]
fn the_keys_and_the_values_of_a_dict_literal_run_in_turns() {
    same_as_cpython(
        "the_keys_and_the_values_of_a_dict_literal_run_in_turns",
        indoc! {"
            def show(s: str) -> str:
                print(s)
                return s

            count: list[int] = []

            def bump() -> int:
                count.append(1)
                return len(count)

            print({show('k1'): show('v1'), 'k2': show('v2'), show('k3'): 'v3'})
            print({bump(): bump(), 10: 20, bump(): bump()})
        "},
    );
}

#[test]
fn a_method_of_a_dict_as_a_value_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            def f(d: dict[str, int]) -> None:
                print(d.keys)
        "}),
        "a method of this type as a value: dict[str, int]"
    );
}

/// As `BUILD_MAP` and `DICT_UPDATE` do, the items before the first `**`
/// make the `dict`, and each run of items after a `**` makes a `dict` of
/// its own, so all its keys run before the first `hash`.
#[test]
fn a_dict_display_merges_each_mapping_of_a_double_star() {
    same_as_cpython(
        "a_dict_display_merges_each_mapping_of_a_double_star",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and other.n == self.n


            def k(n: int) -> K:
                print('k', n)
                return K(n)


            d = {'a': 1, 'b': 2}
            e = {'b': 20, 'c': 30}
            print({**d}, {**d, **e}, {'x': 0, **d, 'a': 10, 'z': 9, **e})
            c = {**d}
            c['a'] = 5
            print(d, c)
            m = {1: 'a'}
            print({**d, **m}, {**m, 2: 'b', **m})
            h = {k(1): 1, **{k(2): 2}, k(3): 3, k(1): 4}
            print(len(h), [key.n for key in h], list(h.values()))
        "},
    );
}

#[test]
fn a_call_of_a_method_that_the_prelude_lacks_is_unsupported() {
    let source = indoc! {"
        def f(s: set[int]) -> None:
            s.pop()
    "};
    assert_eq!(unsupported(source), "a call of this method");
}

/// `setdefault` looks for the key once, so a collision of the `hash`
/// calls `__eq__` once, as in CPython.
#[test]
fn setdefault_of_a_dict_runs() {
    same_as_cpython(
        "setdefault_of_a_dict_runs",
        indoc! {"
            class Tok:
                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, Tok) and self.n == other.n

                def __hash__(self) -> int:
                    return 1


            class Lexer:
                @classmethod
                def number(cls) -> int:
                    return NUMBERS.setdefault(cls, len(NUMBERS))


            class Sub(Lexer):
                pass


            NUMBERS: dict[type[Lexer], int] = {}
            d: dict[str, int] = {}
            print(d.setdefault('a', 1), d.setdefault('a', 2), d)
            g: dict[str, list[int]] = {}
            g.setdefault('x', []).append(1)
            g.setdefault('x', []).append(2)
            g.setdefault('y', []).append(3)
            print(g)
            o: dict[str, int | None] = {}
            print(o.setdefault('k'), o.setdefault('k', 5), o)
            t = {Tok(1): 'one'}
            print(t.setdefault(Tok(2), 'two'))
            print(t.setdefault(Tok(1), 'uno'))
            print(len(t), [k.n for k in t])
            print(Lexer.number(), Sub.number(), Lexer.number())
        "},
    );
}

/// An item of a `set` and a key of a `dict` may be of any type with a
/// `hash`, and an object of a class may be in one when each class that
/// descends from its class has a `hash`.
#[test]
fn a_set_and_a_dict_of_a_type_with_a_hash_run() {
    same_as_cpython(
        "a_set_and_a_dict_of_a_type_with_a_hash_run",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum, auto

            class Cor(Enum):
                AZUL = auto()
                VERDE = auto()

            @dataclass(frozen=True)
            class No:
                valor: int
                nome: str | None
                cor: Cor
                chave: int | str
                proximo: 'No | None'

            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, Ponto) and self.x == other.x

                def __hash__(self) -> int:
                    return self.x

            class Ponto3(Ponto):
                pass

            def tamanho(
                a: set[int],
                b: set[float],
                c: set[bool],
                d: set[str | None],
                e: set[Cor],
                f: set[No],
                g: dict[Ponto, list[int]],
                h: set[int | str | None],
                i: dict[Cor | No | float, int],
            ) -> int:
                return len(a) + len(b) + len(c) + len(d) + len(e) + len(f) + len(g) + len(h) + len(i)

            print('ok')
        "},
    );
}

/// CPython raises `TypeError` when it takes the `hash` of an object
/// without one, and the compiler refuses the type of a `set` or of a key
/// of a `dict` of an object without a `hash`. A value of `object` may be
/// a list.
#[test]
fn a_set_and_a_dict_key_without_a_hash_are_unsupported() {
    for (source, ty) in [
        (
            indoc! {"
            def f(s: set[list[int]]) -> None:
                pass
        "},
            "set[list[int]]",
        ),
        (
            indoc! {"
            def f(d: dict[list[int], int]) -> None:
                pass
        "},
            "dict[list[int], int]",
        ),
        (
            indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, Ponto) and self.x == other.x

            def f(s: set[Ponto]) -> None:
                pass
        "},
            "set[Ponto]",
        ),
        (
            indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __hash__(self) -> int:
                    return self.x

            class Ponto3(Ponto):
                def __eq__(self, other: object) -> bool:
                    return False

            def f(s: set[Ponto]) -> None:
                pass
        "},
            "set[Ponto]",
        ),
        (
            indoc! {"
            from dataclasses import dataclass

            @dataclass
            class Ponto:
                x: int

            def f(d: dict[Ponto, int]) -> None:
                pass
        "},
            "dict[Ponto, int]",
        ),
        (
            indoc! {"
            from dataclasses import dataclass

            @dataclass(frozen=True)
            class Ponto:
                xs: list[int]

            def f(s: set[Ponto]) -> None:
                pass
        "},
            "set[Ponto]",
        ),
        (
            indoc! {"
            from dataclasses import dataclass

            @dataclass
            class Ponto:
                x: int

            def f(s: set[int | Ponto]) -> None:
                pass
        "},
            "set[int | Ponto]",
        ),
        (
            indoc! {"
            def f(s: set[int | list[int]]) -> None:
                pass
        "},
            "set[int | list[int]]",
        ),
        // The text of a long type is cut.
        (
            indoc! {"
                def f(s: set[tuple[list[int], dict[str, int], dict[str, float], dict[str, bool], dict[str, str]]]) -> None:
                    pass
            "},
            "set[tuple[list[int], dict[str, int], dict[str, float], dict[str, bool], dict[str...",
        ),
    ] {
        assert_eq!(
            unsupported(source),
            format!("a parameter of this type: {ty}"),
            "{source}"
        );
    }
}

#[test]
fn hash_of_a_value_runs_as_cpython_does() {
    same_as_cpython(
        "hash_of_a_value_runs_as_cpython_does",
        indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, Ponto) and self.x == other.x

                def __hash__(self) -> int:
                    return self.x

            def h(x: int | float | None) -> int:
                return hash(x)

            print(hash(0), hash(7), hash(-1), hash(-2), hash(1073741823), hash(-1073741824))
            print(hash(True), hash(False), hash(2.0), hash(-1.0), hash(-0.0), h(-1), h(3.0))
            print(hash(Ponto(5)), hash(Ponto(-1)), hash(Ponto(-7)))
        "},
    );
}

#[test]
fn an_error_of_hash_in_hash_has_the_traceback_of_cpython() {
    same_as_cpython(
        "an_error_of_hash_in_hash_has_the_traceback_of_cpython",
        indoc! {"
            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    return isinstance(other, Ponto) and self.x == other.x

                def __hash__(self) -> int:
                    return 10 // self.x

            print(hash(Ponto(5)))
            print(hash(Ponto(0)))
        "},
    );
}

#[test]
fn hash_outside_31_bits_stops_the_program() {
    stops_at_the_int_limit(
        "hash_outside_31_bits_stops_the_program",
        indoc! {"
            print(hash(3))
            print(hash('abc'))
        "},
        "3\n",
        2,
        "    print(hash('abc'))\n          ~~~~^^^^^^^\n",
        "-4594863902769663758",
    );
}

#[test]
fn hash_of_a_value_without_a_hash_is_unsupported() {
    let source = indoc! {"
        from dataclasses import dataclass

        @dataclass
        class Ponto:
            x: int

        print(hash(Ponto(1)))
    "};
    assert_eq!(unsupported(source), "hash of this type: Ponto");
}

#[test]
fn a_dict_literal_with_len_and_subscripts_runs() {
    same_as_cpython(
        "a_dict_literal_with_len_and_subscripts_runs",
        indoc! {"
            def chave(s: str) -> str:
                print('chave', s)
                return s

            def valor(n: int) -> int:
                print('valor', n)
                return n

            d: dict[str, int] = {}
            print(len(d))
            d['a'] = 1
            d['b'] = 2
            d['a'] = 3
            print(len(d), d['a'], d['b'])
            e = {chave('x'): valor(1), chave('y'): valor(2), chave('x'): valor(3)}
            print(len(e), e['x'], e['y'])
            f: dict[int, str] = {}
            for i in range(100):
                f[i * 7] = str(i)
            print(len(f), f[0], f[693], f[350])
            g: dict[int | float | bool, str] = {1: 'a', 1.0: 'b', True: 'c'}
            print(len(g), g[1])
            h = {1: 2, 3: 4, 5: 6, 7: 8, 9: 10, 11: 12, 13: 14}
            print(len(h), h[13])
            print(d['z'])
        "},
    );
}

/// The `hash` and `==` of a key run as in CPython: a literal takes the
/// `hash` of each key after it evaluates every item, and a search puts the
/// key of the `dict` on the left of `==`.
#[test]
fn a_dict_calls_hash_and_eq_of_a_key_as_cpython_does() {
    same_as_cpython(
        "a_dict_calls_hash_and_eq_of_a_key_as_cpython_does",
        indoc! {"
            from enum import Enum

            class Cor(Enum):
                AZUL = 1
                VERDE = 2

            class Ponto:
                x: int

                def __init__(self, x: int) -> None:
                    print('ponto', x)
                    self.x = x

                def __eq__(self, other: object) -> bool:
                    print('eq', self.x, isinstance(other, Ponto) and other.x)
                    return isinstance(other, Ponto) and self.x == other.x

                def __hash__(self) -> int:
                    print('hash', self.x)
                    return self.x % 2

                def __repr__(self) -> str:
                    return 'Ponto(' + str(self.x) + ')'

            d = {Ponto(1): 'a', Ponto(3): 'b', Ponto(1): 'c'}
            print(len(d))
            print(d[Ponto(3)])
            d[Ponto(5)] = 'd'
            print(len(d))
            cores = {Cor.AZUL: 1.5, Cor.VERDE: -0.0}
            print(cores[Cor.VERDE], cores[Cor.AZUL])
            n: dict[str | None, int] = {None: 1, 'a': 2}
            print(n[None], n['a'])
            u: dict[int | str, float] = {}
            for i in range(20):
                u[i] = i / 2
                u[str(i)] = -i / 2
            print(len(u), u[7], u['7'])
            print(d[Ponto(7)])
        "},
    );
}

#[test]
fn a_dict_writes_its_items_in_the_order_of_insertion() {
    same_as_cpython(
        "a_dict_writes_its_items_in_the_order_of_insertion",
        indoc! {"
            from dataclasses import dataclass

            @dataclass(frozen=True)
            class Ponto:
                x: int
                y: int

            vazio: dict[str, int] = {}
            print(vazio, repr(vazio), str(vazio), f'{vazio}')
            d = {'b': 1, 'a': 2, \"it's\": 3}
            d['b'] = 4
            print(d)
            print(repr(d), str(d), f'<{d}>')
            ds: list[dict[str, int] | dict[str, list[float]]] = [d, {'x': [1.5, -0.0]}]
            print(ds)
            aninhado: dict[int, dict[float, str | None]] = {1: {2.5: None}, 3: {}}
            print(aninhado)
            pontos = {Ponto(1, 2): 'p', Ponto(-1, 0): 'q'}
            print(pontos)
            u: dict[int | str | None, list[int] | None] = {None: None, 1: [1], 'um': []}
            print(u)
            f: dict[int, int] = {}
            for i in range(30):
                f[i * i % 17] = i
            print(f)
            o: dict[str, object] = {}
            o['eu'] = o
            o['x'] = d
            print(o)
        "},
    );
}

#[test]
fn in_get_pop_clear_and_copy_of_a_dict_run() {
    same_as_cpython(
        "in_get_pop_clear_and_copy_of_a_dict_run",
        indoc! {"
            def padrao() -> int:
                print('padrao')
                return -1

            d = {'a': 1, 'b': 2, 'c': 3}
            print('a' in d, 'z' in d, 'a' not in d)
            print(d.get('a'), d.get('z'), d.get('z', None), d.get('b', 0), d.get('z', padrao()))
            x = d.get('z', 'nada')
            print(x)
            print(d.pop('b'), d, len(d))
            print(d.pop('b', 7), d.pop('b', None), d.pop('c', None), d)
            e = d.copy()
            e['n'] = 9
            print(d, e)
            muitos: dict[int, str] = {}
            for i in range(40):
                muitos[i] = str(i)
            for i in range(0, 40, 3):
                muitos.pop(i)
            print(muitos.copy())
            for i in range(0, 40, 2):
                muitos.pop(i, '')
            copia = muitos.copy()
            copia[100] = 'cem'
            print(copia, len(copia))
            d.clear()
            print(d, len(d), d.get('a'))
            d['q'] = 5
            print(d)
            vazio: dict[str, int] = {}
            print(vazio.copy(), vazio.pop('a', 0))
            f = {1.5: 'x'}
            print(f.pop(1.5))
            f.pop(2.5)
        "},
    );
}

#[test]
fn a_copy_of_a_dict_goes_on_after_a_removal_from_the_dict() {
    same_as_cpython(
        "a_copy_of_a_dict_goes_on_after_a_removal_from_the_dict",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    return 0

                def __eq__(self, other: object) -> bool:
                    global armed
                    if armed:
                        armed = False
                        d.pop(keys[2])
                    return isinstance(other, K) and self.n == other.n


            armed = False
            keys = [K(i) for i in range(9)]
            d: dict[K, int] = {}
            for k in keys:
                d[k] = k.n
            for k in keys[3:]:
                d.pop(k)
            armed = True
            e = d.copy()
            print([k.n for k in e], [k.n for k in d])
        "},
    );
}

#[test]
fn a_pop_of_a_missing_key_raises_key_error_with_its_repr() {
    same_as_cpython(
        "a_pop_of_a_missing_key_raises_key_error_with_its_repr",
        indoc! {"
            from dataclasses import dataclass

            @dataclass(frozen=True)
            class Ponto:
                x: int

            d = {Ponto(1): \"it's\"}
            print(d[Ponto(1)])
            print(d.pop(Ponto(2)))
        "},
    );
}

#[test]
fn a_for_over_a_dict_its_keys_and_its_values_runs() {
    same_as_cpython(
        "a_for_over_a_dict_its_keys_and_its_values_runs",
        indoc! {"
            def soma(d: dict[str, int]) -> int:
                total = 0
                for v in d.values():
                    total += v
                return total

            d: dict[str, int] = {'b': 1, 'a': 2, 'c': 3}
            for k in d:
                print(k, d[k])
            for k in d.keys():
                if k == 'a':
                    continue
                print('chave', k)
            else:
                print('fim')
            for v in d.values():
                if v == 2:
                    break
                print('valor', v)
            else:
                print('nunca')
            print(soma(d))
            d.pop('b')
            d['b'] = 10
            for k in d:
                d[k] = d[k] * 2
            print(d)
            vazio: dict[int, float] = {}
            for x in vazio:
                print(x)
            else:
                print('vazio')
            grande: dict[int, list[int]] = {}
            for i in range(50):
                grande[i] = [i]
            for i in range(0, 50, 2):
                grande.pop(i)
            n = 0
            for i in grande:
                n += i + grande[i][0]
            print(n)
        "},
    );
}

/// A `for` over a `dict` that changes raises `RuntimeError` at the
/// iterable, as in CPython, even when the change comes in the last turn.
#[test]
fn a_for_over_the_items_of_a_dict_takes_any_pattern() {
    same_as_cpython(
        "a_for_over_the_items_of_a_dict_takes_any_pattern",
        indoc! {"
            d = {'a': 1, 'b': 2}
            for k, *v in d.items():
                print(k, v)
            for *a, b in d.items():
                print(a, b)
            for [x, y] in d.items():
                print(x, y)
            print([(k, v) for k, *v in d.items()])
            for (p, q), r in {(1, 2): 3}.items():
                print(p, q, r)
            for p, q in {(1, 2): 3}:
                print(p, q)
            for p, *t in {'xyz'}:
                print(p, t)
        "},
    );
}

#[test]
fn a_for_over_a_dict_that_changes_raises_runtime_error() {
    for (name, body) in [
        ("grows", "d[k + k] = 0"),
        ("shrinks_last", "if k == 'c':\n        d.pop('a')"),
        ("grows_last", "if k == 'c':\n        d['z'] = 0"),
        ("same_size", "d.pop(k)\n    d[k + 'x'] = 0"),
        ("values", "d.clear()"),
    ] {
        let iter = if name == "values" { "d.values()" } else { "d" };
        same_as_cpython(
            &format!("a_for_over_a_dict_that_changes_raises_runtime_error_{name}"),
            &format!(
                "d: dict[str, int] = {{'a': 1, 'b': 2, 'c': 3}}\nfor k in {iter}:\n    print(k)\n    {body}\nprint('fim')\n"
            ),
        );
    }
}

/// An iterator over a `dict` or a `set` that reached its end stays at the
/// end, as in CPython, and a second `for` sees no change of the container.
#[test]
fn an_ended_iterator_over_a_dict_or_a_set_stays_ended() {
    same_as_cpython(
        "an_ended_iterator_over_a_dict_or_a_set_stays_ended",
        indoc! {"
            d = {1: 'a'}
            e = enumerate(d)
            for i, k in e:
                print(i, k)
            d[2] = 'b'
            for i, k in e:
                print('de novo', i, k)
            r = reversed(d)
            for k in r:
                print(k)
            d[3] = 'c'
            for k in r:
                print('de novo', k)
            itens = enumerate(d.items())
            for i, kv in itens:
                print(i, kv)
            d.pop(1)
            for i, kv in itens:
                print('de novo', i, kv)
            s = {1}
            z = zip(s, 'xy')
            for a, b in z:
                print(a, b)
            s.add(5)
            for a, b in z:
                print('de novo', a, b)
            print('fim')
        "},
    );
}

#[test]
fn a_for_over_the_items_of_a_dict_runs() {
    same_as_cpython(
        "a_for_over_the_items_of_a_dict_runs",
        indoc! {"
            def total(d: dict[str, float]) -> float:
                soma = 0.0
                for nome, valor in d.items():
                    soma += valor
                    print(nome, valor)
                return soma

            precos: dict[str, float] = {'pao': 0.5, 'leite': 4.25}
            print(total(precos))
            idades: dict[str, int | None] = {'ana': 3, 'bia': None}
            for nome, idade in idades.items():
                if idade is None:
                    print(nome, 'sem idade')
                    continue
                print(nome, idade + 1)
            else:
                print('fim')
            for nome, idade in idades.items():
                idades.pop(nome)
        "},
    );
}

#[test]
fn a_for_over_the_items_of_a_dict_takes_the_pair() {
    same_as_cpython(
        "a_for_over_the_items_of_a_dict_takes_the_pair",
        indoc! {"
            class C:
                par: tuple[str, int] = ('', 0)

            def mostra(d: dict[str, int] | dict[int, int]) -> None:
                for par in d.items():
                    print(par)

            d = {'a': 1, 'b': 2}
            mostra(d)
            mostra({3: 4})
            for par in d.items():
                print(par[0].upper(), par[1] + 1, len(par))
            print([p for p in d.items()], sorted(p for p in d.items() if p[1] > 1))
            c = C()
            for c.par in d.items():
                print(c.par)
            for [k, v] in d.items():
                print(k, v)
            for par in d.items():
                d['c'] = 3
        "},
    );
}

#[test]
fn equal_and_not_equal_of_dicts_run() {
    same_as_cpython(
        "equal_and_not_equal_of_dicts_run",
        indoc! {"
            class Valor:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, Valor) and self.n == other.n

            a = {'x': 1, 'y': 2}
            b = {'y': 2, 'x': 1}
            c = {'x': 1, 'y': 3}
            print(a == b, a != b, a == c, a != c, a == a)
            b.pop('x')
            print(a == b)
            b['x'] = 1
            print(a == b, b)
            vazio: dict[str, int] = {}
            print(vazio == vazio.copy(), a == vazio)
            print([a, c] == [b, c], [a] == [c])
            o: object = a
            print(o == b, o == c, o == 1)
            u: int | dict[str, int] = a
            print(u == b, u == 3, u != c)
            v = {1: Valor(1), 2: Valor(2)}
            w = {2: Valor(2), 1: Valor(1)}
            print(v == w)
        "},
    );
}

/// A key may hold uniform values, whose `hash` comes from their class.
#[test]
fn a_key_of_uniform_items_has_a_hash() {
    same_as_cpython(
        "a_key_of_uniform_items_has_a_hash",
        indoc! {"
            k: frozenset[int | str] = frozenset([1, 'a'])
            d = {k: 1}
            print(d[k], k in d, {k})
        "},
    );
}

/// A `float` of the program is an object, so a `nan` in a `dict` or in a
/// list is equal to itself, as CPython takes the same object as equal.
#[test]
fn a_nan_in_a_dict_is_equal_to_itself() {
    same_as_cpython(
        "a_nan_in_a_dict_is_equal_to_itself",
        indoc! {"
            f = {'n': float('nan')}
            x = float('nan')
            xs = [x]
            print(f == f, x == x, xs == xs, x in xs, xs == [float('nan')])
        "},
    );
}

#[test]
fn dicts_of_two_types_compare_their_keys_and_values() {
    same_as_cpython(
        "dicts_of_two_types_compare_their_keys_and_values",
        indoc! {"
            def same(x: object, y: object) -> bool:
                return x == y


            a = {'x': 1}
            b = {'x': 1.0}
            print(a == b, {1: 2} == {1.0: 2}, {1: 2} == {True: 2.0}, {1: 'a'} == {1: 2})
            print(same({1: [1]}, {1.0: [1.0]}), same({'a': 1}, {1: 1}), same({1: 2}, {1: 2, 3: 4}))
        "},
    );
}

#[test]
fn an_operator_with_assignment_updates_a_value_of_a_dict() {
    same_as_cpython(
        "an_operator_with_assignment_updates_a_value_of_a_dict",
        indoc! {"
            def count(words: list[str]) -> dict[str, int]:
                d: dict[str, int] = {}
                for w in words:
                    if w not in d:
                        d[w] = 0
                    d[w] += 1
                return d


            print(count(['a', 'b', 'a']))
            totals = {'x': 1.5}
            totals['x'] += 2.0
            names = {1: 'a'}
            names[1] += 'b'
            lists = {'k': [[1, 2]]}
            lists['k'][0][1] -= 5
            print(totals, names, lists)
        "},
    );
}

#[test]
fn an_operator_with_assignment_on_a_missing_key_raises() {
    same_as_cpython(
        "an_operator_with_assignment_on_a_missing_key_raises",
        indoc! {"
            d = {'a': 1}
            d['b'] += 1
        "},
    );
}

/// `popitem` removes the last item, after removals and insertions too,
/// and an empty `dict` raises `KeyError`.
#[test]
fn popitem_removes_the_last_item() {
    same_as_cpython(
        "popitem_removes_the_last_item",
        indoc! {"
            d = {'a': 1, 'b': 2, 'c': 3}
            print(d.popitem(), d)
            d.pop('a')
            d['z'] = 9
            print(d.popitem(), d.popitem(), d, len(d))
            d['x'] = 5
            d['y'] = 6
            print(d, d.popitem(), d)
            e: dict[int, list[str]] = {}
            for i in range(20):
                e[i] = [str(i)]
            for i in range(15):
                k, v = e.popitem()
                if i % 4 == 0:
                    e[k * 10] = v
            print(e)
            for i in range(30):
                e[i + 100] = []
            print(e, len(e))
            vazio: dict[str, int] = {}
            print(vazio.popitem())
        "},
    );
}

/// A `for` over a `dict` reads the flag and the item that `next` gives as
/// values, to the end of the `dict`, in a function and in the module. A
/// `str` past the last item is a valid `str` that no read sees.
#[test]
fn a_for_over_a_dict_runs_to_the_end() {
    same_as_cpython(
        "a_for_over_a_dict_runs_to_the_end",
        indoc! {"
            def junta(d: dict[str, str]) -> str:
                s = ''
                for v in d.values():
                    s += v
                for k in d:
                    s += k
                for k, v in d.items():
                    s += k + v
                return s


            def conta(d: dict[str, list[int]]) -> int:
                n = 0
                for k, xs in d.items():
                    xs.append(len(k))
                    n += len(xs)
                return n


            d = {'a': 'x', 'b': 'y', 'c': 'z'}
            d.pop('b')
            print(junta(d), junta({}))
            for v in d.values():
                print(v)
            for k, v in d.items():
                print(k, v)
            listas: dict[str, list[int]] = {'um': [1], 'dois': []}
            print(conta(listas), listas)
            n: dict[int, str | None] = {1: None, 2: 'b'}
            for k, nada in n.items():
                print(k, nada)
            for k in d:
                d[k + k] = k
        "},
    );
}

/// A value of `Mapping[K, V]` keeps the object of the `dict`, and a call on
/// it converts the values of the `dict` to the values of the `Mapping`.
#[test]
fn a_mapping_takes_each_dict() {
    same_as_cpython(
        "a_mapping_takes_each_dict",
        indoc! {"
            from typing import Mapping


            def mostra(m: Mapping[str, int | None]) -> None:
                print(len(m), m['a'], 'a' in m, 'z' in m, 'z' not in m)
                for k in m:
                    print(k, m[k])
                for k, v in m.items():
                    print(k, v)
                print(m.get('a'), m.get('z'), m.get('z', 7), m.get('a', 'x'), m.get('z', None))
                print(m.get('z', 2.5), m.keys(), m.values(), m.items())
                print(m, repr(m), f'{m}', m == {'a': 1, 'b': 2}, m != {'a': 1, 'b': 2})
                if m:
                    print('cheio', bool(m), not m)


            mostra({'a': 1, 'b': 2})
            mostra({'a': None, 'b': 3})
            vazio: dict[str, int] = {}
            mostra(vazio)
            m: Mapping[str, int] = {'a': 1}
            print(m, {k: v + 1 for k, v in m.items()}, [k for k in m])
        "},
    );
}

/// A view of the keys, of the values or of the pairs of a `Mapping` keeps
/// the view of the `dict`.
#[test]
fn a_view_of_a_mapping_keeps_the_view_of_the_dict() {
    same_as_cpython(
        "a_view_of_a_mapping_keeps_the_view_of_the_dict",
        indoc! {"
            from typing import ItemsView, KeysView, Mapping, NamedTuple, ValuesView


            class P(NamedTuple):
                x: int
                y: int


            def views(m: Mapping[str, int | None]) -> None:
                ks = m.keys()
                vs = m.values()
                its = m.items()
                print(ks, vs, its, len(ks), len(vs), len(its), bool(ks), not vs)
                print('a' in ks, None in vs, 2 in vs, ('a', 1) in its, ('a', None) in its)
                for k in ks:
                    print(k)
                for v in vs:
                    print(v)
                for k, v in its:
                    print(k, v)


            def tipos(ks: KeysView[int | None], vs: ValuesView[str | None]) -> None:
                print(ks, vs, 1 in ks, None in ks, 'a' in vs, None in vs)


            def pares(its: ItemsView[int, int | None]) -> None:
                print(its, P(1, 2) in its, (1, 2.0) in its, (1, None) in its, (3, 1) in its)
                print((1.0, 2) in its, (True, 2) in its)


            views({'a': 1, 'b': 2})
            views({'a': None, 'b': 3})
            d = {1: 'a', 2: 'b'}
            tipos(d.keys(), d.values())
            pares({1: 2}.items())
            e: dict[int, int | None] = {1: None, 2: 3}
            pares(e.items())
        "},
    );
}

/// The `[]` and the `get` of a `Mapping` take a key of `None` when the
/// keys may be `None`.
#[test]
fn a_mapping_takes_a_key_of_none() {
    same_as_cpython(
        "a_mapping_takes_a_key_of_none",
        indoc! {"
            from dataclasses import dataclass
            from typing import Mapping


            @dataclass(frozen=True)
            class P:
                x: int


            def chaves(m: Mapping[str | None, int]) -> None:
                print(m[None], m['a'], m.get(None), m.get(None, 0), m.get('z'), m.get('z', 5))


            def objetos(m: Mapping[P | None, str], p: P) -> None:
                print(m[None], m.get(None), m.get(p), m.get(None, 'x'), m[P(1)])


            d: dict[str | None, int] = {None: 1, 'a': 2}
            chaves(d)
            p = P(1)
            o: dict[P | None, str] = {None: 'n', p: 'p'}
            objetos(o, p)
            e: dict[str | None, int] = {'a': 3}
            chaves(e)
        "},
    );
}

/// `in` on a `Mapping` or on its keys looks for a key of another type by
/// its `hash`, as in CPython.
#[test]
fn a_mapping_looks_for_a_key_of_another_type() {
    same_as_cpython(
        "a_mapping_looks_for_a_key_of_another_type",
        indoc! {"
            from typing import KeysView, Mapping


            def contem(m: Mapping[int, str], x: object) -> None:
                print(x in m, x in m.keys())


            def chaves(ks: KeysView[object], x: object) -> None:
                print(x in ks)


            d = {1: 'a', 2: 'b'}
            contem(d, 1)
            contem(d, 1.0)
            contem(d, True)
            contem(d, None)
            contem(d, 'a')
            contem(d, (1,))
            chaves(d.keys(), 2)
            chaves({'a': 1}.keys(), 'a')
        "},
    );
}

/// A `Mapping` of values of a structural type, as a `Mapping` of
/// `Mapping`, passes each `dict` as it is, and a `Mapping` is an
/// `Iterable` of its keys.
#[test]
fn a_mapping_of_mappings_keeps_each_dict() {
    same_as_cpython(
        "a_mapping_of_mappings_keeps_each_dict",
        indoc! {"
            from typing import Iterable, Mapping, NamedTuple


            class P(NamedTuple):
                x: int
                y: int


            def aninhado(m: Mapping[str, Mapping[str, int | None]]) -> None:
                for k, v in m.items():
                    print(k, v, len(v), v.get('a'))
                print({k: len(v) for k, v in m.items()})


            def junta(xs: Iterable[str]) -> str:
                s = ''
                for x in xs:
                    s += x
                return s


            def pontos(m: Mapping[str, tuple[int, int]]) -> None:
                print(m['a'], m.get('a'), ('a', (1, 2)) in m.items())


            aninhado({'x': {'a': 1}, 'y': {'b': None, 'a': 2}})
            print(junta({'a': 1, 'b': 2}), junta({'c': 1}.keys()), junta({1: 'd'}.values()))
            pontos({'a': (1, 2)})
            pontos({'a': P(1, 2)})
        "},
    );
}

#[test]
fn a_mapping_raises_for_a_missing_key() {
    same_as_cpython(
        "a_mapping_raises_for_a_missing_key",
        indoc! {"
            from typing import Mapping


            def falta(m: Mapping[str, int]) -> int:
                return m['z']


            print(falta({'a': 1}))
        "},
    );
}

#[test]
fn a_mapping_raises_for_a_key_without_a_hash() {
    same_as_cpython(
        "a_mapping_raises_for_a_key_without_a_hash",
        indoc! {"
            from typing import Mapping


            def contem(m: Mapping[int, str], x: object) -> None:
                print(x in m)


            contem({1: 'a'}, 1)
            contem({1: 'a'}, [1])
        "},
    );
}

/// CPython compares a view of the keys or of the pairs as a `set`, which
/// the compiler does for the view of a `dict` alone.
#[test]
fn a_comparison_of_a_view_of_a_mapping_is_unsupported() {
    assert_eq!(
        unsupported(indoc! {"
            from typing import KeysView


            def f(ks: KeysView[str]) -> None:
                print(ks == {'a'})
        "}),
        "a comparison of a view of a mapping"
    );
}

/// The checker takes a `dict` of `NamedTuple` as a `Mapping` of tuples of
/// other types, and a value that the program sees stops the program.
#[test]
fn a_mapping_of_tuples_that_may_be_named_stops_the_program() {
    stops_at_the_named_tuple_limit(
        "a_mapping_of_tuples_that_may_be_named_stops_the_program",
        indoc! {"
            from typing import Mapping, NamedTuple


            class P(NamedTuple):
                x: str
                y: str


            def f(m: Mapping[str, tuple[str, str | None]]) -> None:
                print(m['a'])


            d: dict[str, tuple[str, str]] = {'a': P('a', 'b')}
            f(d)
        "},
        "",
        "  File \"{file}\", line 14, in <module>\n    \
             f(d)\n    \
             ~^^^\n  \
             File \"{file}\", line 10, in f\n    \
             print(m['a'])\n          \
             ~^^^^^\n",
    );
}

#[test]
fn a_tuple_with_a_list_in_a_uniform_key_raises_unhashable() {
    same_as_cpython(
        "a_tuple_with_a_list_in_a_uniform_key_raises_unhashable",
        indoc! {"
            d: dict[int | str, int] = {1: 2}
            t = (1, [2])
            print(t, d)
            k: object = t
            print(k in d)
        "},
    );
}

#[test]
fn dict_makes_a_dict_of_a_dict_of_pairs_and_of_keywords() {
    same_as_cpython(
        "dict_makes_a_dict_of_a_dict_of_pairs_and_of_keywords",
        indoc! {"
            vazio: dict[str, int] = dict()
            print(vazio)
            d = {'a': 1, 'b': 2}
            e = dict(d)
            e['c'] = 3
            print(d, e, e is d)
            print(dict([('a', 1), ('b', 2)]), dict(zip('abc', range(3))))
            print(dict(enumerate('xyz')), dict(d.items()), dict((('a', 1), ('b', 2))))
            print(dict(a=1, b=2), dict([('a', 1)], b=2, a=5), dict(d, z=0))
            print(dict((str(i), i * i) for i in range(4)))
            pares: list[tuple[str, bool]] = [('a', True)]
            f: dict[str, int] = dict(pares)
            print(f)
            g: dict[str, object] = dict([('a', 1), ('b', 'x')])
            print(g, dict([((1, 2), 'a')]))
            muitos: dict[int, int] = {}
            for i in range(30):
                muitos[i] = i
            for i in range(0, 30, 2):
                muitos.pop(i)
            print(dict(muitos))
        "},
    );
}

#[test]
fn dict_runs_its_arguments_before_it_takes_the_items() {
    same_as_cpython(
        "dict_runs_its_arguments_before_it_takes_the_items",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n % 2

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and self.n == other.n

                def __repr__(self) -> str:
                    return 'K' + str(self.n)


            def par(n: int) -> tuple[str, int]:
                print('par', n)
                return (str(n), n)


            def chave(n: int) -> tuple[K, int]:
                print('chave', n)
                return (K(n), n)


            def valor(n: int) -> int:
                print('valor', n)
                return n


            print(dict(map(par, range(3)), x=valor(9)))
            print(dict(((str(n), par(n)[1]) for n in range(3)), x=valor(9)))
            d = dict(map(chave, range(4)))
            print(d)
            print(dict(d))
            print(dict(zip([K(1), K(1)], 'ab')))
        "},
    );
}

#[test]
fn dict_of_a_dict_that_changes_raises_runtime_error() {
    same_as_cpython(
        "dict_of_a_dict_that_changes_raises_runtime_error",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    return 0

                def __eq__(self, other: object) -> bool:
                    global armed
                    if armed:
                        armed = False
                        d[K(5)] = 5
                    return isinstance(other, K) and self.n == other.n


            armed = False
            keys = [K(i) for i in range(3)]
            d: dict[K, int] = {}
            for k in keys:
                d[k] = k.n
            d.pop(keys[2])
            armed = True
            e = dict(d)
        "},
    );
}

#[test]
fn dict_of_items_that_are_not_pairs_is_unsupported() {
    for (source, what) in [
        (
            "print(dict([['a', 'b']]))\n",
            "a dict of items of this type: list[list[str]]",
        ),
        (
            indoc! {"
                d = {'a': 1}
                print(dict(**d))
            "},
            "a call of dict with ** arguments",
        ),
    ] {
        assert_eq!(unsupported(source), what);
    }
}

/// An `Iterator` is never a `dict`, also in a program that has one.
#[test]
fn dict_and_update_take_an_iterator_of_pairs() {
    same_as_cpython(
        "dict_and_update_take_an_iterator_of_pairs",
        indoc! {"
            from typing import Iterator


            def pairs(n: int) -> Iterator[tuple[int, str]]:
                for i in range(n):
                    yield i, str(i)


            def f(d: dict[int, str], it: Iterator[tuple[int, str]]) -> None:
                d.update(it)
                print(d, dict(it), dict(pairs(2)))


            f({1: 'a'}, pairs(3))
            f({1: 'a'}, zip([5, 6], ['b', 'c']))
        "},
    );
}

/// CPython takes an object with `keys` as a mapping.
#[test]
fn dict_of_an_object_with_keys_is_unsupported() {
    for param in ["C", "Iterable[tuple[str, int]]"] {
        let source = format!(
            indoc! {"
                from typing import Iterable, Iterator


                class C:
                    def __iter__(self) -> Iterator[tuple[str, int]]:
                        return iter([('a', 1)])

                    def keys(self) -> list[str]:
                        return ['a']


                def f(x: {}) -> None:
                    print(dict(x))


                f(C())
            "},
            param
        );
        assert_eq!(unsupported(&source), "a dict of an object with keys");
    }
    let source = indoc! {"
        from typing import NamedTuple


        class N(NamedTuple):
            keys: tuple[str, int]


        print(dict(N(('a', 1))))
    "};
    assert_eq!(unsupported(source), "a dict of an object with keys");
}

#[test]
fn update_takes_a_dict_pairs_and_keywords() {
    same_as_cpython(
        "update_takes_a_dict_pairs_and_keywords",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n % 2

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and self.n == other.n

                def __repr__(self) -> str:
                    return 'K' + str(self.n)


            def alvo(d: dict[str, int]) -> dict[str, int]:
                print('alvo')
                return d


            def par(n: int) -> tuple[str, int]:
                print('par', n)
                return (str(n), n)


            def valor(n: int) -> int:
                print('valor', n)
                return n


            d = {'a': 1, 'b': 2}
            print(d.update({'b': 20, 'c': 3}), d)
            d.update([('d', 4)], e=5, a=10)
            print(d)
            d.update(zip('xy', range(2)))
            d.update(d)
            d.update()
            d.update(z=0)
            print(d)
            alvo(d).update(map(par, range(3)), w=valor(9))
            alvo(d).update([(str(n), par(n)[1]) for n in range(3)], w=valor(8))
            print(d)
            dict.update(d, {'q': 1}, r=2)
            print(d)
            vazio: dict[str, int] = {}
            vazio.update(a=1, b=2, c=3, d=4, e=5, f=6, g=7)
            print(vazio)
            e: dict[K, int] = {K(1): 1}
            e.update({K(3): 3, K(1): 10})
            print(e)
            e.update(zip([K(5), K(3)], [5, 30]))
            print(e)
            o: dict[int | str, int] = {1: 1}
            o.update(a=2)
            o.update([(2, 2)])
            print(o)
        "},
    );
}

#[test]
fn update_of_a_dict_that_changes_raises_runtime_error() {
    same_as_cpython(
        "update_of_a_dict_that_changes_raises_runtime_error",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    return 0

                def __eq__(self, other: object) -> bool:
                    global armed
                    if armed:
                        armed = False
                        d[K(5)] = 5
                    return isinstance(other, K) and self.n == other.n


            armed = False
            keys = [K(i) for i in range(3)]
            d: dict[K, int] = {}
            for k in keys:
                d[k] = k.n
            e: dict[K, int] = {K(0): 0}
            armed = True
            e.update(d)
        "},
    );
}

#[test]
fn update_with_star_arguments_is_unsupported() {
    let source = indoc! {"
        d = {1: 0}
        xs = [[(2, 0)]]
        d.update(*xs)
    "};
    assert_eq!(
        unsupported(source),
        "a call of update of dict with these arguments"
    );
    let source = indoc! {"
        d = {'a': 0}
        d.update(**d)
    "};
    assert_eq!(
        unsupported(source),
        "a call of update of dict with ** arguments"
    );
}

#[test]
fn dict_and_update_take_each_pair_as_a_generator_gives_it() {
    same_as_cpython(
        "dict_and_update_take_each_pair_as_a_generator_gives_it",
        indoc! {"
            d = {1: 0}
            d.update((k + 1, 0) for k in [5, 6] if k not in d)
            d.update(((k, v) for k, v in [(7, 8)]))
            print(d)
            ks = dict((k, (v, k)) for k, v in d.items())
            print(ks, dict(p for p in d.items()), dict(p for p in zip('ab', 'cd')))
            d.update((k + 1, 0) for k in d)
        "},
    );
}

#[test]
fn fromkeys_takes_any_iterable() {
    same_as_cpython(
        "fromkeys_takes_any_iterable",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n % 2

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and self.n == other.n

                def __repr__(self) -> str:
                    return 'K' + str(self.n)


            def chaves() -> list[K]:
                print('chaves')
                return [K(1), K(3), K(1)]


            def valor() -> list[int]:
                print('valor')
                return []


            def faz(n: int) -> K:
                print('faz', n)
                return K(n)


            print('lista')
            d = dict.fromkeys(chaves(), valor())
            print(d)
            d[K(3)].append(1)
            print(d)
            print('dict')
            e = dict.fromkeys(d, 0)
            print(e)
            print('set')
            s = {K(1), K(2), K(3)}
            print(dict.fromkeys(s, 'x'))
            print('frozenset')
            print(dict.fromkeys(frozenset(s), True))
            print('map')
            print(dict.fromkeys(map(faz, range(3)), 0))
            print('views')
            print(dict.fromkeys(d.keys(), 1), dict.fromkeys(e.items(), 2))
            print('outro')
            print(d.fromkeys('ab', 5))
            print(dict.fromkeys((i * i for i in range(4)), 0))
            xs: list[str] | set[str] = {'a'}
            print(dict.fromkeys(xs, 1))
            vazio: dict[str, int | None] = dict.fromkeys(['a', 'b'])
            print(vazio)
        "},
    );
}

#[test]
fn fromkeys_reads_a_dict_or_a_set_that_changes() {
    same_as_cpython(
        "fromkeys_reads_a_dict_or_a_set_that_changes",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    return 0

                def __eq__(self, other: object) -> bool:
                    global armed
                    if armed:
                        armed = False
                        for i in range(10, 20):
                            d[K(i)] = i
                            s.add(K(i))
                    return isinstance(other, K) and self.n == other.n


            armed = False
            d: dict[K, int] = {K(0): 0, K(1): 1}
            s = {K(0), K(1)}
            armed = True
            print(sorted([k.n for k in dict.fromkeys(d, 0)]))
            armed = True
            print(sorted([k.n for k in dict.fromkeys(s, 0)]))
        "},
    );
}

/// `|`, `-` and `^` of a view of the keys or of the items of a `dict` make
/// a `set` of the left operand, where the keys of a `dict` keep their
/// hashes, and then take the right operand, which goes to `hash` again.
#[test]
fn a_view_of_a_dict_takes_or_sub_and_xor() {
    same_as_cpython(
        "a_view_of_a_dict_takes_or_sub_and_xor",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n % 3

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and self.n == other.n

                def __repr__(self) -> str:
                    return 'K' + str(self.n)


            d = {1: 'a', 2: 'b', 3: 'c'}
            e = {3: 'c', 4: 'd'}
            print(d.keys() | {5}, d.keys() - {1}, d.keys() ^ {1, 9})
            print(d.keys() | e.keys(), d.keys() - e.keys(), d.keys() ^ e.keys())
            print({5} | d.keys(), {1, 7} - d.keys(), {1, 7} ^ d.keys())
            print(d.keys() | [7, 8], [1, 7] - d.keys(), (1, 7) ^ d.keys())
            print(d.items() | {(9, 'z')}, d.items() - {(1, 'a')}, d.items() ^ {(1, 'a'), (5, 'e')})
            print({(1, 'a')} - d.items(), d.keys() | ['x'])
            s = {10, 1}
            t = s
            s |= d.keys()
            print(s, t, s is t)
            s -= d.keys()
            print(s)
            s ^= e.keys()
            print(s)
            ks = {K(1): 1, K(2): 2}
            print('or')
            r = ks.keys() | {K(4)}
            print(sorted([k.n for k in r]))
            print('ror')
            r = {K(4)} | ks.keys()
            print(sorted([k.n for k in r]))
            print('sub')
            r = ks.keys() - [K(1)]
            print(sorted([k.n for k in r]))
            print('xor')
            r = ks.keys() ^ {K(2), K(5)}
            print(sorted([k.n for k in r]))
            print('items')
            r2 = ks.items() | {(K(7), 7)}
            print(len(r2))
        "},
    );
}

#[test]
fn a_frozenset_with_a_view_of_a_dict_is_unsupported() {
    assert_eq!(
        unsupported("print(frozenset({1}) | {1: 2}.keys())"),
        "an operator on a frozenset and a view of a dict"
    );
}

/// The `&` of a view of a `dict` runs the `intersection` of a bigger `set`
/// with the view, and otherwise takes each item of the other operand that
/// the view has, from the smaller of two views.
#[test]
fn a_view_of_a_dict_takes_and() {
    same_as_cpython(
        "a_view_of_a_dict_takes_and",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n % 3

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and self.n == other.n

                def __repr__(self) -> str:
                    return 'K' + str(self.n)


            d = {1: 'a', 2: 'b', 3: 'c'}
            e = {3: 'c', 4: 'd'}
            print(d.keys() & {1, 5}, {1, 5} & d.keys(), d.keys() & {1, 2, 3, 4, 5})
            print(d.keys() & e.keys(), e.keys() & d.keys(), d.keys() & [3, 2, 9], (2, 2) & d.keys())
            print(d.items() & {(1, 'a'), (2, 'x')}, d.items() & e.items(), [(3, 'c')] & d.items())
            print(d.keys() & e)
            s = {3, 1}
            s &= d.keys()
            print(s)
            ks = {K(1): 1, K(2): 2, K(4): 4}
            print('small set')
            r = ks.keys() & {K(4), K(5)}
            print(sorted([k.n for k in r]))
            print('big set')
            r = {K(4), K(1), K(7), K(8)} & ks.keys()
            print(sorted([k.n for k in r]))
            print('list')
            r = ks.keys() & [K(2), K(9)]
            print(sorted([k.n for k in r]))
            print('views')
            other = {K(2): 0}
            r = other.keys() & ks.keys()
            print(sorted([k.n for k in r]))
            print('items')
            r2 = ks.items() & [(K(1), 1), (K(2), 3)]
            print(len(r2))
        "},
    );
}

#[test]
fn the_and_of_a_view_and_items_of_another_type_is_unsupported() {
    assert_eq!(
        unsupported("print({1: 'a'}.keys() & {1.0})"),
        "the & of a view of a dict and items of another type"
    );
}

/// The `^` of two views of the items of `dict`s removes from a copy of the
/// left `dict` each pair that the right one also has, and compares the
/// values with `==`, as `dictitems_xor` does.
#[test]
fn two_views_of_the_items_of_dicts_take_xor() {
    same_as_cpython(
        "two_views_of_the_items_of_dicts_take_xor",
        indoc! {"
            class V:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, V) and self.n == other.n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __repr__(self) -> str:
                    return 'V' + str(self.n)


            d = {1: 'a', 2: 'b', 3: 'c'}
            e = {3: 'c', 2: 'x', 4: 'd'}
            print(d.items() ^ e.items(), e.items() ^ d.items(), d.items() ^ d.items())
            f: dict[str, V] = {'a': V(1), 'b': V(2), 'c': V(3)}
            g: dict[str, V] = {'b': V(2), 'c': V(4), 'z': V(5)}
            print('xor')
            r = f.items() ^ g.items()
            print(sorted([k for k, v in r]))
            print(d.items() ^ {(1, 'a')})
        "},
    );
}

/// `isdisjoint` of a view of a `dict` goes over the smaller of the view and
/// a `set` or another view, and over any other iterable, as in CPython.
#[test]
fn a_view_of_a_dict_takes_isdisjoint() {
    same_as_cpython(
        "a_view_of_a_dict_takes_isdisjoint",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n % 3

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and self.n == other.n


            d = {1: 'a', 2: 'b'}
            e = {3: 'c'}
            vazio: dict[int, str] = {}
            print(d.keys().isdisjoint({3}), d.keys().isdisjoint({2, 5, 6}), d.keys().isdisjoint([7, 1]))
            print(d.keys().isdisjoint(e.keys()), d.keys().isdisjoint(d.keys()), d.keys().isdisjoint(e))
            k = vazio.keys()
            print(k.isdisjoint(k), d.keys().isdisjoint(frozenset({2})), d.items().isdisjoint({(1, 'a')}))
            print(d.items().isdisjoint([(1, 'b')]), d.items().isdisjoint(e.items()))
            ks = {K(1): 1, K(2): 2}
            print('small')
            print(ks.keys().isdisjoint({K(4)}))
            print('big')
            print(ks.keys().isdisjoint({K(4), K(5), K(2)}))
            print('list')
            print(ks.keys().isdisjoint([K(5), K(2)]))
        "},
    );
}

/// A view of the keys or of the pairs of a `dict` in a `list` or a `tuple`
/// compares as a `set`, with a `set` or a `frozenset` on either side, as in
/// CPython, where the `__eq__` of a `set` leaves a view to the view.
#[test]
fn a_view_of_a_dict_in_a_list_compares_as_a_set() {
    same_as_cpython(
        "a_view_of_a_dict_in_a_list_compares_as_a_set",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and self.n == other.n


            d = {1: 2, 3: 4}
            e = {1: 'a', 3: 'b'}
            print([d.keys()] == [d.keys()], [d.keys()] == [e.keys()], [d.keys()] != [{1}])
            print([d.items()] == [d.items()], [d.items()] == [e.items()])
            print((d.items(), 1) == (d.items(), 1), {1, 3} in [d.keys()], d.keys() in [d.keys()])
            print([{1, 3}] == [d.keys()], [d.keys()] == [frozenset({1, 3})])
            print([{(1, 2), (3, 4)}] == [d.items()], [d.values()] == [d.values()])
            a = {K(1): 0, K(2): 0}
            b = {K(1): 'x', K(2): 'y'}
            print('keys')
            print([a.keys()] == [b.keys()])
            print('items')
            print([a.items()] == [{(K(1), 0), (K(2), 0)}])
            print('set')
            print([{K(1), K(2)}] == [a.keys()])
            print('frozenset')
            print([frozenset({K(1), K(2)})] == [a.keys()])
        "},
    );
}

/// The prelude cannot look for a key in a view of the pairs, so the
/// program stops at the comparison of a view of the keys with a view of
/// the pairs of the same size.
#[test]
fn a_view_of_the_keys_and_a_view_of_the_pairs_in_a_list_stop_the_program() {
    let name = "a_view_of_the_keys_and_a_view_of_the_pairs_in_a_list_stop_the_program";
    let output = run(
        name,
        indoc! {"
            d = {1: 2}
            e: dict[tuple[int, int], int] = {(1, 2): 0}
            print([d.items()] == [e.keys()])
            print([e.keys()] == [d.items()])
        "},
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "True\n");
    assert!(
        String::from_utf8_lossy(&output.stderr).ends_with(
            "spython: the wasmgc backend does not support a comparison of a view of the keys and a view of the pairs of a dict\n"
        ),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(1));
}

/// A view of the keys or of the pairs of a `dict` in a `list` orders as a
/// `set`, and the order of a view and a value that is no `set` raises, as
/// in CPython.
#[test]
fn a_view_of_a_dict_in_a_list_orders_as_a_set() {
    same_as_cpython(
        "a_view_of_a_dict_in_a_list_orders_as_a_set",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and self.n == other.n


            a = {K(1): 0, K(2): 0}
            p = [a.keys(), a.keys()]
            q = [a.keys(), {K(1): 5, K(2): 6, K(3): 7}.keys()]
            print('keys')
            print(p < q, q > p, q >= q)
            xs = [{K(1)}, a.keys()]
            ys = [{K(1)}, a.keys()]
            ys[1] = {K(1), K(2), K(3)}
            print('set')
            print(ys > xs, xs < ys)
            fs = [frozenset({K(1)}), a.keys()]
            gs = [frozenset({K(1)}), a.keys()]
            gs[1] = frozenset({K(1), K(2), K(3)})
            print('frozenset')
            print(gs > fs, fs <= gs)
            it = [a.items(), {(K(1), 0)}]
            jt = [a.items(), {(K(1), 0)}]
            jt[0] = {(K(1), 0), (K(2), 0), (K(3), 0)}
            print('items')
            print(it < jt, jt >= it)
            zs = [a.keys(), 3]
            ws = [a.keys(), 3]
            ws[0] = 4
            print(zs < ws)
        "},
    );
}

/// A long display of keys whose `hash` calls no method puts them in all at
/// once, since no one can see the order.
#[test]
fn a_long_dict_display_of_str_keys_gives_the_dict_of_cpython() {
    same_as_cpython(
        "a_long_dict_display_of_str_keys_gives_the_dict_of_cpython",
        indoc! {"
            def k(n: int) -> str:
                print('k', n)
                return str(n)


            d = {
                k(0): 0, k(1): 1, k(2): 2, k(3): 3, k(4): 4, k(5): 5, k(6): 6, k(7): 7, k(8): 8,
                k(9): 9, k(10): 10, k(11): 11, k(12): 12, k(13): 13, k(14): 14, k(15): 15,
                k(16): 16, k(17): 17, k(18): 18, k(0): 19, k(20): 20, **{k(21): 21}, k(1): 22,
            }
            print(d)
        "},
    );
}

/// A run of more than 15 items puts each item in right after it runs, and
/// a run ends at 17 items, as `compiler_dict` does in CPython.
#[test]
fn a_long_dict_display_puts_its_items_in_by_runs() {
    same_as_cpython(
        "a_long_dict_display_puts_its_items_in_by_runs",
        indoc! {"
            class K:
                n: int

                def __init__(self, n: int) -> None:
                    self.n = n

                def __hash__(self) -> int:
                    print('hash', self.n)
                    return self.n

                def __eq__(self, other: object) -> bool:
                    print('eq', self.n)
                    return isinstance(other, K) and other.n == self.n


            def k(n: int) -> K:
                print('k', n)
                return K(n)


            e = {k(1): 1}
            a = {
                k(0): 0, k(1): 1, k(2): 2, k(3): 3, k(4): 4, k(5): 5, k(6): 6, k(7): 7, k(8): 8,
                k(9): 9, k(10): 10, k(11): 11, k(12): 12, k(13): 13, k(0): 0,
            }
            b = {
                k(0): 0, k(1): 1, k(2): 2, k(3): 3, k(4): 4, k(5): 5, k(6): 6, k(7): 7, k(8): 8,
                k(9): 9, k(10): 10, k(11): 11, k(12): 12, k(13): 13, k(14): 14, k(0): 0,
            }
            c = {
                k(0): 0, k(1): 1, k(2): 2, k(3): 3, k(4): 4, k(5): 5, k(6): 6, k(7): 7, k(8): 8,
                k(9): 9, k(10): 10, k(11): 11, k(12): 12, k(13): 13, k(14): 14, k(15): 15,
                k(16): 16, k(0): 0,
            }
            d = {
                **e, k(0): 0, k(1): 1, k(2): 2, k(3): 3, k(4): 4, k(5): 5, k(6): 6, k(7): 7,
                k(8): 8, k(9): 9, k(10): 10, k(11): 11, k(12): 12, k(13): 13, k(14): 14,
                k(15): 15, k(16): 16, k(0): 0, **e,
            }
            print(len(a), len(b), len(c), len(d))
        "},
    );
}

#[test]
fn a_typed_dict_is_a_dict_with_keys_of_str() {
    same_as_cpython(
        "a_typed_dict_is_a_dict_with_keys_of_str",
        indoc! {r#"
            from typing import NotRequired, TypedDict


            class P(TypedDict):
                """Um ponto com nome."""

                x: int
                nome: str


            class Q(P, total=False):
                z: float
                tags: NotRequired[list[str]]


            def mostra(p: P) -> str:
                return p["nome"] + "=" + str(p["x"] + 1)


            p: P = {"x": 1, "nome": "a"}
            print(p["x"], p["nome"], mostra(p))
            q = P(x=2, nome="b")
            print(q, q == {"x": 2, "nome": "b"}, q == p)
            q["x"] += 3
            print(q["x"] * 2, len(q), "x" in q, list(q), q.get("nome"))
            r = Q(x=5, nome="c", z=1.5)
            print(r, mostra(r), r["z"] / 2, "tags" in r)
            r["tags"] = ["t"]
            print(r["tags"][0].upper(), r)
            ps: list[P] = [p, q, {"x": 9, "nome": "z"}]
            print(sorted(pp["x"] for pp in ps), [pp["nome"] for pp in ps])
            for k, v in p.items():
                print(k, v)
            print(Q(p, z=2.0), dict(p))
        "#},
    );
}

#[test]
fn a_typed_dict_without_a_key_raises_key_error() {
    same_as_cpython(
        "a_typed_dict_without_a_key_raises_key_error",
        indoc! {r#"
            from typing import TypedDict


            class Q(TypedDict, total=False):
                x: int


            def f(q: Q) -> int:
                return q["x"]


            print(f(Q()))
        "#},
    );
}

#[test]
fn a_call_of_a_typed_dict_before_its_class_raises_name_error() {
    same_as_cpython(
        "a_call_of_a_typed_dict_before_its_class_raises_name_error",
        indoc! {"
            from typing import TypedDict


            def f() -> None:
                print(P(x=1))


            f()


            class P(TypedDict):
                x: int
        "},
    );
}

/// The class of a `TypedDict` is a value, whose class is
/// `typing._TypedDictMeta`.
#[test]
fn a_typed_dict_is_a_value() {
    same_as_cpython(
        "a_typed_dict_is_a_value",
        indoc! {"
            from typing import TypedDict

            class P(TypedDict):
                x: int

            class Q(P):
                y: str

            def go(o: object) -> object:
                return o

            p = P(x=1)
            t = P
            xs: list[object] = [P, Q, 1]
            print(P, P.__name__, P is P, P is Q, p, t, t.__name__, Q.__module__, xs)
            print(type(P), type(go(Q)), type(t), type(xs[0]).__name__, isinstance(go(P), type))
            print(Q(x=1, y='a'))
        "},
    );
}

#[test]
fn a_typed_dict_in_a_function_is_unsupported() {
    let what = unsupported(indoc! {"
        from typing import TypedDict


        def f() -> None:
            class P(TypedDict):
                x: int
    "});
    assert_eq!(what, "a class in a function");
}

/// A `dict` stays whole when the `__hash__` or the `__eq__` of a key raises
/// in the middle of a change, since it tests the key before it writes, and
/// an `update` stops at the key that raised, as in CPython.
#[test]
fn a_dict_stays_whole_when_a_key_raises() {
    same_as_cpython(
        "a_dict_stays_whole_when_a_key_raises",
        indoc! {"
            class K:
                def __init__(self, v: int, raises: str = '') -> None:
                    self.v = v
                    self.raises = raises

                def __hash__(self) -> int:
                    if self.raises == 'hash':
                        raise ValueError(f'hash {self.v}')
                    return self.v % 4

                def __eq__(self, other: object) -> bool:
                    if isinstance(other, K):
                        if other.raises == 'eq':
                            raise TypeError(f'eq {self.v} {other.v}')
                        return self.v == other.v
                    return False

                def __repr__(self) -> str:
                    return f'K{self.v}'


            d: dict[K, int] = {}
            for i in range(6):
                d[K(i)] = i
            for key in [K(9, 'hash'), K(4, 'eq')]:
                try:
                    d[key] = 9
                except (ValueError, TypeError) as e:
                    print(e)
            print(d, len(d))
            try:
                d.update([(K(10), 10), (K(11, 'hash'), 11), (K(12), 12)])
            except ValueError as e:
                print(e)
            print(d, len(d))
            for key in [K(8, 'eq'), K(3, 'hash')]:
                try:
                    print(key in d)
                except (ValueError, TypeError) as e:
                    print(e)
                try:
                    print(d.pop(key))
                except (ValueError, TypeError) as e:
                    print(e)
                try:
                    print(d.get(key))
                except (ValueError, TypeError) as e:
                    print(e)
            d[K(13)] = 13
            print(d, len(d))
        "},
    );
}

/// An iterator of a `dict` that changed size raises again after the size
/// comes back, as `di_used = -1` of CPython does, and so do its views and
/// its reverse. A key that comes after the keys that the iterator expects
/// raises once.
#[test]
fn an_iterator_of_a_dict_that_changed_raises_again() {
    same_as_cpython(
        "an_iterator_of_a_dict_that_changed_raises_again",
        indoc! {"
            def rest(keys: enumerate[str]) -> None:
                for _ in range(2):
                    try:
                        for i, k in keys:
                            print(i, k)
                    except RuntimeError as e:
                        print(e)


            for reverse in [False, True]:
                d = {'a': 1, 'b': 2, 'c': 3}
                keys = enumerate(reversed(d)) if reverse else enumerate(d)
                for i, k in keys:
                    print(i, k)
                    break
                d['x'] = 0
                rest(keys)
                d.pop('x')
                rest(keys)
                keys = enumerate(reversed(d)) if reverse else enumerate(d)
                for i, k in keys:
                    print(i, k)
                    break
                d.pop('c' if reverse else 'a')
                d['x'] = 0
                rest(keys)
            d = {'a': 1, 'b': 2}
            values = enumerate(d.values())
            for i, v in values:
                print(i, v)
                break
            d['q'] = 1
            for _ in range(2):
                try:
                    for i, v in values:
                        print(i, v)
                except RuntimeError as e:
                    print(e)
                d.pop('q', 0)
            try:
                for k in d:
                    d[k + k] = 0
            except RuntimeError as e:
                print(e, len(d))
        "},
    );
}

#[test]
fn a_del_removes_a_key_of_a_dict() {
    same_as_cpython(
        "a_del_removes_a_key_of_a_dict",
        indoc! {"
            d = {'a': 1, 'b': 2, 'c': 3}
            del d['a']
            print(d, len(d))
            d['a'] = 4
            print(d)
            del d['b'], d['c']
            print(d)
            try:
                del d['b']
            except KeyError as e:
                print(repr(e))
            n = {1: 'um', 2: 'dois'}
            del n[1]
            print(n)
            del n[3]
        "},
    );
}

/// `del` takes the `hash` of the key of an empty `dict`, and `pop` does not.
#[test]
fn a_del_takes_the_hash_of_the_key_of_an_empty_dict() {
    succeeds_as_cpython(
        "a_del_takes_the_hash_of_the_key_of_an_empty_dict",
        indoc! {"
            class H:
                def __hash__(self) -> int:
                    print('hash')
                    return 1


            def f(d: dict[object, int], k: object) -> None:
                try:
                    del d[k]
                except (KeyError, TypeError) as e:
                    print(type(e).__name__)
                try:
                    d.pop(k)
                except (KeyError, TypeError) as e:
                    print(type(e).__name__)
                try:
                    print(d.pop(k, 3), d.pop(k, None))
                except TypeError as e:
                    print(e)


            f({}, [1])
            f({}, H())
            f({1: 2}, [1])
            f({1: 2}, H())
            d = {'a': 1}
            del d['a']
            try:
                del d['a']
            except KeyError as e:
                print(e)
        "},
    );
}

/// Keys whose `hash`es are negative and the same in the low bits collide in
/// every slot of the first probe, and a removal leaves the others in place.
#[test]
fn keys_with_negative_hashes_that_collide_are_found_after_a_removal() {
    same_as_cpython(
        "keys_with_negative_hashes_that_collide_are_found_after_a_removal",
        indoc! {"
            d: dict[int, int] = {-1: 0, -2: 0}
            for k in range(1, 40):
                d[-1024 * k] = k
            print(len(d), d[-1024 * 7], -1024 * 39 in d, -1024 * 40 in d, d[-1], d[-2])
            for k in range(1, 40, 3):
                del d[-1024 * k]
            del d[-1]
            print(len(d), -1024 * 4 in d, -1024 * 5 in d, -1 in d, d[-2])
            print(sorted(d.items())[:4])
        "},
    );
}

/// A key or an item of `object` has the hash and the `==` of its value.
#[test]
fn an_object_of_any_type_is_a_key() {
    same_as_cpython(
        "an_object_of_any_type_is_a_key",
        indoc! {"
            from dataclasses import dataclass
            from enum import Enum
            class A:
                pass
            class H:
                def __init__(self, n: int) -> None:
                    self.n = n
                def __hash__(self) -> int:
                    print('hash')
                    return self.n
                def __eq__(self, o: object) -> bool:
                    return isinstance(o, H) and self.n == o.n
            @dataclass(frozen=True)
            class F:
                x: int
            class Cor(Enum):
                AZUL = 1
            def f(n: int) -> int:
                return n
            a = A()
            s: set[object] = {1, 1.0, True, 'a', None, (1, 'a'), 2.5, a, a, H(1), H(1), F(1), F(1), Cor.AZUL, f, f, A, int, frozenset({1}), range(3), range(3)}
            print(len(s), a in s, 'a' in s, F(1) in s, f in s, A in s, int in s, frozenset({1}) in s, Cor.AZUL in s, 1 in s, (1, 'a') in s, range(3) in s)
            d: dict[object, int] = {1: 1, 'a': 2, (1, 2): 3}
            d[None] = 4
            d[1.0] = 5
            print(d, d['a'], d.get((1, 2)), d.get(a), list(d))
            print(hash(a) == hash(a))
            def unicos[T](xs: list[T]) -> set[T]:
                return set(xs)
            def conta[K](xs: list[K]) -> dict[K, int]:
                r: dict[K, int] = {}
                for x in xs:
                    r[x] = r.get(x, 0) + 1
                return r
            def grupos[K, V](ps: list[tuple[K, V]]) -> dict[K, list[V]]:
                r: dict[K, list[V]] = {}
                for k, v in ps:
                    r.setdefault(k, []).append(v)
                return r
            print(sorted(unicos([3, 1, 3])), conta(['a', 'b', 'a'])['a'] + 1, conta([1, 1]))
            print(grupos([('a', 1), ('b', 2), ('a', 3)]))
            for k, v in conta(['x', 'y']).items():
                print(k.upper(), v)
        "},
    );
}

/// A function, also the one of a method of a list, is an item of a set of
/// `object`.
#[test]
fn a_function_is_a_key_of_an_object() {
    same_as_cpython(
        "a_function_is_a_key_of_an_object",
        indoc! {"
            from typing import Callable
            def solta(x: object) -> object:
                return x
            def f(n: int) -> int:
                return n
            xs = [1]
            s: set[object] = {f, xs.append, 1, 'a'}
            print(len(s), f in s, xs.append in s, [2].append in s, hash(solta(f)) == hash(solta(f)))
            def unicos[T](xs: list[T]) -> list[T]:
                vistos: set[T] = set()
                r: list[T] = []
                for x in xs:
                    if x not in vistos:
                        vistos.add(x)
                        r.append(x)
                return r
            hs: list[Callable[[int], int]] = [f, lambda n: n + 1, f]
            print([h(1) for h in unicos(hs)])
        "},
    );
}

/// A value without a hash raises `TypeError` when it becomes a key of
/// `object` or of a type variable.
#[test]
fn an_object_without_a_hash_raises_type_error() {
    let values = ["[1]", "{1: 2}", "{1}", "(1, [2])", "U()", "G([1])"];
    for (i, value) in values.into_iter().enumerate() {
        same_as_cpython(
            &format!("an_object_without_a_hash_raises_type_error_{i}"),
            &formatdoc! {"
            from dataclasses import dataclass
            class U:
                def __eq__(self, o: object) -> bool:
                    return True
            @dataclass(frozen=True)
            class G:
                x: object
            def conta[K](xs: list[K]) -> dict[K, int]:
                r: dict[K, int] = {{}}
                for x in xs:
                    r[x] = r.get(x, 0) + 1
                return r
            s: set[object] = set()
            try:
                s.add({value})
            except TypeError as e:
                print(e)
            def solta(x: object) -> object:
                return x
            o = solta({value})
            try:
                print(hash(o))
            except TypeError as e:
                print(e)
            try:
                print({{o}})
            except TypeError as e:
                print(e)
            try:
                print(o in s, o in {{1: 2}})
            except TypeError as e:
                print(e)
            print(conta([{value}]))
            "},
        );
    }
}

/// A key that is no exact `str` moves the entries of a table of `str` alone
/// to a new one, even when the `dict` has the key, which a loop sees.
#[test]
fn a_member_of_a_str_enum_moves_the_items_of_a_dict_of_str() {
    succeeds_as_cpython(
        "a_member_of_a_str_enum_moves_the_items_of_a_dict_of_str",
        indoc! {"
            from enum import IntEnum, StrEnum


            class C(StrEnum):
                A = 'a'
                Z = 'z'


            class N(IntEnum):
                ONE = 1


            def items() -> dict[str, int]:
                d = {'x': 1, 'y': 2, 'a': 3, 'b': 4, 'c': 5}
                del d['x']
                return d


            def assign(key: str) -> None:
                d = items()
                seen: list[str] = []
                for k in d:
                    seen.append(k)
                    if k == 'y':
                        d[key] = 10
                print(seen, d)


            def default(key: str) -> None:
                d = items()
                seen: list[str] = []
                for k in d:
                    seen.append(k)
                    if k == 'y':
                        print(d.setdefault(key, 7))
                print(seen, d)


            def update(key: str) -> None:
                d = items()
                seen: list[str] = []
                for k in d:
                    seen.append(k)
                    if k == 'y':
                        d.update({key: 6})
                print(seen, d)


            def objects(key: object) -> None:
                d: dict[object, int] = {'x': 1, 'y': 2, 'a': 3, 'b': 4, 'c': 5}
                del d['x']
                seen: list[object] = []
                for k in d:
                    seen.append(k)
                    if k == 'y':
                        d[key] = 10
                print(seen, d)


            def general() -> None:
                d: dict[str, int] = {C.Z: 1, 'y': 2, 'a': 3, 'b': 4, 'c': 5}
                del d['z']
                seen: list[str] = []
                for k in d:
                    seen.append(k)
                    if k == 'y':
                        d[C.A] = 10
                print(seen, d)


            for key in ('a', C.A):
                assign(key)
                default(key)
                update(key)
                objects(key)
            general()
        "},
    );
}
