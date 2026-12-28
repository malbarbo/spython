# Plano: a fatia 7, a linguagem completa

Status: in progress, from 9f360568

Este plano detalha a fatia 7 do [plano do backend
WasmGC](003-wasmgc-backend.md). A fatia 7 era "Imagens e programas
interativos", e o usuário a mandou para a fase do REPL, a fatia 10, em
13/nov/2026, junto com o `input`, o `...` como comando e o capítulo 09.
No lugar dela
entra a linguagem completa, que é o subconjunto estático do Python 3.13
que o spython aceita no nível 5, com `try` e com o protocolo de iteração.
A fatia 8, "Nível 5 por partes", fica contida nesta, e os inteiros
grandes passam a ser a fatia 8.

Revisto pelo [plano do modelo de objeto](010-object-model.md), de
22/nov/2026, nos pontos marcados no texto e na ordem dos itens
pendentes.

## O subconjunto estático

Um programa está no subconjunto quando o checker o aceita no nível 5. O
`dynamic-type` já recusa um valor de tipo `Any` ou `Unknown` (decisão 15
do plano do backend), como o resultado de `eval`, `getattr` e `open`. No
que sobra, o tipo de cada valor é conhecido antes de o programa rodar, e
cada construção tem um significado que o tipo estático decide.

A fatia compila tudo isso, com três exceções. A primeira é o que precisa
de um módulo que o spython não tem, como `asyncio` para `async def`. A
segunda é o que muda o próprio programa enquanto ele roda, como uma
metaclasse ou `__getattr__`. A terceira é a lista da seção "O que fica de
fora", que o usuário decidiu.

O checker ainda aceita boa parte do que fica de fora, como `exec`,
`setattr`, `hasattr`, `dir()`, `1j`, `b"ab"`, `async def`, `metaclass=`,
`__getattr__`, `del c.x`, `except*` e `.send`. A parte 7k dá um
diagnóstico a cada um (decisão 3 do plano do backend). Ela também cobre
as recusas do compilador que não são de uma construção, como "a field
that __init__ may not assign" e "two methods of the same name". No fim da
fatia, o compilador nunca encontra um `Unsupported` num programa que o
checker aceitou.

## Onde a fatia começa

Para medir o que falta, cerca de 290 programas pequenos, um por
construção, rodaram no compilador e no CPython 3.13, com
`PYTHONHASHSEED=0`. Três revisores acrescentaram outros cem. O compilador
já cobre quase todos os métodos de `str` e de `list`, o básico de `dict` e
de `set`, as compreensões, o `lambda`, as closures, a herança com os
métodos especiais, as uniões com `isinstance`, `T | None`, o `sorted` com
`key=`, a atribuição encadeada e o `assert` com mensagem.

O portão do corpus não pegou os buracos dos níveis 0 a 4, porque o corpus
não usa essas construções. A tabela mostra o que o checker aceita e o
compilador recusa, com o primeiro nível em que o checker aceita.

| Construção | Nível |
|---|---|
| `print(..., end="")` e `sep=` | 0 |
| o formato de f-string, como `{x:.2f}`, `{n:03d}`, `{x!r}` e `{x=}` | 0 |
| `str()` e f-string de `None` e de uma união, como `f"{x}"` com `x: int \| None` | 0 |
| uma variável com valores de mais de um tipo, como `m = None` e depois `m = x` | 0 |
| `s.split(",")`, `split` com `maxsplit`, `rsplit`, `splitlines`, um argumento nomeado num método de `str` | 0 |
| `~n`, `<<`, `>>`, `:=`, `exit()`, `pow` com três argumentos, `bin`, `hex`, `oct` | 0 |
| `List`, `Dict`, `Optional`, `Union`, `Final`, `Literal`, `Self`, `Never`, `cast`, `overload`, `assert_never` de `typing` | 0 |
| a conta com `int \| float`, o tipo que `int ** int` dá (decisão 11) | 0 |
| uma união ou `object` que pode guardar uma lista, como `int \| list[int]` | 0 |
| `divmod`, `partition` e o desempacotamento do resultado | 0 |
| `list("abc")`, `list(range(3))`, `reversed`, `sorted("cba")`, `set(s)`, `dict()`, `max(..., key=len)` | 0 |
| uma função genérica, como `def f[T](x: T) -> T` | 0 |
| `class C():`, `class C(object):` e o apelido `Forma = A \| B` | 2 |
| `@dataclass(order=True)`, `field()`, `replace` | 2 |
| `Cor(1)`, `Cor["A"]`, `len(Cor)`, `IntEnum`, `StrEnum` | 2 |
| uma classe de exceção do aluno e o `raise` dela | 2 |
| a literal de tupla, `for a, b in pares` | 3 |
| `xs[i] += 1`, `d[k] += 1`, `m[i][j] += 1` | 3 |
| `[0] * n`, `xs += ys`, `xs < ys`, a atribuição a uma fatia | 3 |
| `enumerate`, `zip`, `range` como valor, `sum(d.values())`, `sum(xs, 0.0)` | 3 |
| `for c in Cor` | 3 |
| um atributo que só o `__init__` atribui, sem anotação no corpo da classe | 4 |
| um método especial numa dataclass, além de `__str__` e `__repr__`, e `__post_init__` | 4 |
| a herança entre uma dataclass e uma classe comum | 4 |
| `setdefault`, `update`, `popitem` e `fromkeys` de `dict`, `items()` fora do `for` | 4 |
| os métodos de `set`, como `union`, `update`, `issubset` e `pop` | 4 |
| `key=len`, `map(str, xs)`, um método ligado como valor | 4 |
| `@staticmethod`, `@classmethod`, `@property`, um atributo de classe com valor | 4 |
| uma classe genérica, uma classe dentro de função, um default num `def` interno | 4 |
| `__abs__`, `__int__`, `__float__`, `__pos__`, `__invert__`, `__index__`, `__round__`, `__delitem__`, `__reversed__`, `__lshift__` | 4 |
| `try`, `with`, `del`, `nonlocal`, `yield` | 5 |

O plano da fatia 6 diz que o checker exige a anotação no corpo da classe.
Ele exige só para uma atribuição no corpo. Um `self.saldo = saldo` no
`__init__`, sem `saldo: float` no corpo, passa no nível 4, e o compilador
o recusa. É a forma mais comum de escrever uma classe.

Os inteiros de 31 bits também aparecem cedo. `2 ** 31` e `100000 *
100000` no nível 0 e `fat(13)` com um laço no nível 3 param o programa,
onde o CPython escreve o valor.

### Os limites do checker

As sondas acharam programas do subconjunto que o checker recusa:

- Um `lambda` dentro de um contexto de tipo `object`, como o argumento de
  `print`, recebe `object` no parâmetro. `print(max(xs, key=lambda p:
  p.i))` falha e `m = max(xs, key=lambda p: p.i)` passa.
- `filter(lambda x: x > 1, xs)` deixa o parâmetro `Unknown` em qualquer
  contexto.
- Um default num `lambda`, como `lambda x, k=2: x * k`, dá `Unknown |
  Literal[2]` ao parâmetro.
- `return sum(xs)` com `xs: list[float]` e resultado `float` falha,
  porque `sum([])` é o `int` 0. O checker está certo, e falta a sugestão
  de escrever `sum(xs, 0.0)`.
- `e.args` e `StopIteration.value` são `Any`, e o `dynamic-type` os
  recusa.

Os quatro primeiros são programas comuns, e a parte 7d os corrige antes
da iteração. O primeiro sumiu com o rebase do fork sobre o ruff 0.17.6.
No fork, o `lambda` de uma chamada com overloads recebe os tipos de
parâmetro em que os overloads concordam, e o `literal_declarations` faz o
default literal de um `lambda` declarar o tipo do parâmetro. O spython põe
no erro da soma uma nota que sugere `sum(..., 0.0)`. O último fica de
fora. O limite do `ty` com os geradores está na seção "Geradores, para o
fim".

## O que a fatia entrega

As partes seguem o nível do checker e as dependências. A tupla vem antes
da iteração, porque `enumerate`, `zip` e `items()` dão tuplas. A iteração
que o prelude faz sem exceção vem antes das exceções, porque o nível 3 a
usa. O `__next__` do aluno vem depois das exceções, porque termina com
`StopIteration`. A função com `yield` fica para o fim do plano do backend,
por decisão do usuário, e a seção "Geradores, para o fim" guarda o que a
análise achou.

Em 27/nov/2026, com as partes 7a a 7c e os itens 21 a 26 feitos, o
usuário pôs as classes e as exceções antes do resto. Os itens guardam os
números, e a ordem do que falta passa a ser esta:

1. 7f, as classes, do item 32 ao 42.
2. 7g, as funções, do item 43 ao 45.
3. 7h, as exceções, do item 46 ao 49.
4. O item 27 inteiro, com o `next(e)` sem default e o `__next__`, que
   lançam o `StopIteration` que o `next()` de `map` e de `filter` já
   captura. Sem as exceções, o `next(e)` dentro da função que o `map`
   chama pararia o programa, onde o CPython termina o laço em silêncio.
5. 7i, o iterador do aluno, no item 50, que usa o mesmo `__next__`.
6. 7e, o `match`, do item 28 ao 31, com o padrão de classe sobre as
   classes e as dataclasses da 7f.
7. 7j e 7k, do item 51 ao 56.

Em 1/dez/2026, com os itens 32 a 38 feitos, o usuário pôs o pygments à
frente, e a ordem segue o que ele usa. O pygments não define genéricos,
nem `match`, nem herança múltipla, nem `nonlocal`, e tem uma classe
aninhada só, num lexer. Ele usa dois `Protocol`, 141 `def` com
`**kwargs`, 175 chamadas com `**d`, 147 `raise`, 78 `try`, 349 módulos e
537 `yield`. A ordem do que falta passa a ser esta:

1. O item 41, só com o `Protocol` com métodos e o `...`.
2. Os itens 43 e 44.
3. 7h, as exceções, do item 46 ao 49.
4. O item 27 inteiro e o item 50.
5. Os módulos, do item 51 ao 54.
6. As funções com `yield`, da seção "Geradores, para o fim".
7. O pygments, da seção "O pygments".
8. O resto, com os itens 39, 40, 42, 45, 28 a 31, 55 e 56, e o `abc` do
   item 41.

**7a. O portão e os buracos dos níveis 0 a 3**

1. As sondas viram um teste do compilador, com o resultado esperado de
   cada uma. Ele falha quando o checker aceita uma sonda que o compilador
   recusa e ela não está na lista do que falta. Cada parte tira itens da
   lista, e a 7k a esvazia.
2. O `print` com `sep`, `end` e `flush` vai para a 7g, no item 44,
   porque é escrito no prelude com `*values`.
3. `split` com separador e `maxsplit`, `rsplit`, `splitlines` e os
   argumentos nomeados dos métodos de `str` e de `list`, pela mesma
   ligação.
4. `~`, `<<`, `>>`, `pow` com três argumentos, `bin`, `oct`, `hex`,
   `ascii`, `int.bit_length`, `int.bit_count`, `float.is_integer`,
   `float.hex`, `float.fromhex`, `conjugate`, `real`, `imag`,
   `numerator` e `denominator`.
5. A conta e a comparação com `int | float`, e o `str()`, o `print` e a
   f-string de `None` e de uma união.
6. Uma lista, um `dict`, um `set` e uma função dentro de uma união ou de
   um `object`, com o `print`, o `==` e o `isinstance`. Antes, a lista
   vira uma classe do prelude, como diz a seção "A lista como classe do
   prelude".
7. A variável com valores de mais de um tipo, que ganha a `Rep` da união
   que o `ty` declara para ela.
8. `:=`, inclusive dentro de uma compreensão, onde o nome é da função em
   volta.
9. De `typing`, os nomes antigos (`List`, `Dict`, `Set`, `Tuple`,
   `Optional`, `Union`), `Final`, `Literal`, `TypeAlias`, `Self`,
   `Never`, `NoReturn`, `TYPE_CHECKING`, `overload`, `override`, `final`,
   `NewType`, `assert_never` e `cast`, que testa o tipo em tempo de
   execução como o `TypeError` do CPython, o comando `type X = ...` e o
   apelido implícito `Forma = A | B`.
10. O operador com atribuição num item, como `xs[i] += 1`, `d[k] += 1`,
    `m[i][j] += 1` e `obj.xs[i] += 1`.
11. `[x] * n` e `n * [x]`, `xs += ys` e `xs *= n` na própria lista, a
    ordem entre listas, `==` e `+` entre `list[int]` e `list[bool]`, e a
    atribuição a uma fatia.
12. `class C():` e `class C(object):`.
13. `sum` de uma lista com `start`.

**7b. Tuplas**

14. A tupla de tamanho fixo, como `tuple[int, str]`, e a de tamanho
    variável, `tuple[int, ...]`, com a literal, o índice constante e o
    variável, `len`, `in`, `count`, `index`, a fatia, `+`, `*`, `==`, a
    ordem, o `hash`, o `print` e o `repr`.
15. O desempacotamento na atribuição e no alvo do `for`, com `*resto`, e a
    troca `a, b = b, a`.
16. A tupla como parâmetro, resultado, item de lista, chave de `dict`,
    item de `set` e chave de `sort`, como em `key=lambda s: (len(s), s)`.
17. `divmod`, `as_integer_ratio`, `partition`, `rpartition`,
    `startswith` e `endswith` com uma tupla, `math.frexp`, `math.modf`,
    `dict.popitem` e `isinstance(x, (A, B))`.
18. `NamedTuple`, uma tupla gerada com nomes nos campos, com o `repr`
    `P(x=1, y=2)` e o desempacotamento, o índice e o `==` da tupla.

**7c. O formato**

19. A minilinguagem de formato do CPython para `int`, `float`, `str`,
    `bool` e um objeto com `__format__`, no formato de f-string, em
    `format()` e em `str.format` com um modelo literal, com os campos
    aninhados, `!r`, `!s`, `!a` e o `=`.
20. O `%` de `str`, com o seu próprio leitor no prelude em Python, que
    lê o modelo, literal ou não, cada vez que o programa roda, e o
    `%(nome)s` sobre um `dict`.

**7d. A iteração do prelude**

21. Os limites do `ty` da seção "Os limites do checker", no fork.
22. O retorno de uma tupla por valor, e o protocolo interno `next() ->
    tuple[bool, T]` no `DictIter` e no `SetIter`.
23. Em Python no prelude, o iterador da lista e o da tupla,
    `enumerate`, `zip`, `map`, `filter`, `reversed`, o objeto `range` e
    as views `keys()`, `values()` e `items()`. O `frozenset`, uma cópia do `Set` sem os métodos que mudam o conjunto,
    com o `hash` do `frozenset` do CPython.
24. `Iterable[T]` e `Iterator[T]` como tipo de parâmetro, de variável e de
    resultado, e `Sequence[T]` e `Mapping[K, V]`, com a conversão do
    item no braço da chamada, como diz a seção "O item 24".
24a. Nenhuma conversão implícita de `bool` para `int` nem de `int` para
    `float`, como diz a decisão de 22/nov/2026. O checker recusa o `bool`
    num operador de `int`, num parâmetro `SupportsIndex` ou `SupportsFloat`
    e num builtin numérico, e o `int` onde se espera um `float`, e o
    compilador perde o `BoolAsInt` e o `IntAsFloat` desses lugares.
    Revogado pelo [plano do modelo de
    objeto](010-object-model.md), que leva essas regras para os
    lints dos níveis.
25. Os consumidores de qualquer iterável: `list()`, `tuple()`, `set()`,
    `frozenset()`, `dict()`, `sorted`, `sum`, `min` e `max` com
    `key` e `default`, `any`, `all`, `join`, `in`, os métodos de `dict` e
    de `set` que recebem um iterável, `math.fsum`, `math.prod`,
    `math.sumprod` e `math.dist`. As operações de conjunto das views
    `keys()` e `items()`, que o CPython compara como `set`, com o `==`, e
    os operadores entre um `set` e um `frozenset`.
26. O desempacotamento de um iterável e o `*` e o `**` numa literal, como
    `[*xs, *ys]`, `{**d}` e `{*xs}`. A chamada com `*xs`, como `f(*xs)` e
    `print(*xs)`, fica para o item 44, como decidido em 26/nov/2026,
    porque depende da ligação de argumentos e do `print` do prelude.
27. `iter` e `next` sobre os iteradores do prelude, e o `__next__`
    público numa base comum. O iterador de `dict` e o de `set` terminam de
    vez, como no CPython, onde um `next` depois do fim não vê mais a
    mudança do `dict`. O `iter()` de um `Iterator` devolve o próprio
    objeto, sem `IterAs`, e o `next()` sobre ele converte o item no
    braço, com o tipo do default quando há um, como o `get`.

**7e. `match`**

28. Os padrões de literal, de captura, `_`, de valor (um membro de Enum
    ou uma constante com ponto), `|`, `as` e a guarda.
29. O padrão de classe, posicional pelo `__match_args__` e por nome, com
    uma dataclass, uma classe do aluno e os tipos builtin, como `int(n)`.
30. O padrão de sequência sobre lista, tupla e `range`, com `*resto`.
31. O padrão de mapeamento sobre `dict`, com `**resto`.

**7f. Classes**

32. A abstração de despacho, antes de qualquer construção nova. A IR
    ganha os nós `Dispatch` e `Implements`, ao lado do
    `IsInstance`, e um módulo do emissor escolhe o mecanismo. A primeira
    versão usa só a cadeia de `ref.test` da fatia 6, sem mudar nenhuma
    saída, com o portão da suíte inteira. Depois entra o id de classe,
    com o `br_table` e o intervalo, escolhido pelo limite da sondagem
    S3. O descritor `$Class` de cada classe, com o nome qualificado, que
    `type(x)`, o `print` de uma classe, as mensagens de `NotImplemented` e
    as exceções usam. Um método que devolve uma tupla por valor, como diz
    a seção "O item 22", dá ao `Dispatch` e ao `br_table` um resultado por
    campo.
33. O atributo que só o `__init__` atribui, e o atributo comum com valor
    no corpo, como `saldo: float = 0.0`, que inicia o campo.
34. O atributo de classe com `ClassVar`, `@staticmethod`, `@classmethod` e
    `@property`, com o setter.
35. `@dataclass` com `order`, `eq`, `frozen`, `unsafe_hash` e `kw_only`,
    `field()` com `default`, `default_factory`, `init`, `repr`, `compare`
    e `kw_only`, `KW_ONLY`, `InitVar`, `__post_init__`,
    `dataclasses.replace`, os métodos especiais numa dataclass e a herança
    entre uma dataclass e uma classe comum.
36. O Enum como valor, com `for c in Cor`, `Cor(1)`, `Cor["A"]`,
    `len(Cor)`, `x in Cor`, os apelidos, `@unique`, `IntEnum`, `StrEnum`,
    um membro com valor de tupla e `__init__`, e `Flag` e `IntFlag`, com
    as partes do `enum.py` que o programa usa traduzidas para o prelude
    em Python: as operações de bits, o `repr` como `<Perm.R|W: 6>`, a
    iteração sobre os membros de uma combinação e o `in`. O `TypedDict`,
    que em tempo de execução é um `dict` com chaves `str` e valores na
    forma uniforme, e cuja leitura usa o tipo que o `ty` dá à chave.
37. `type(x)`, `type(x).__name__`, `type(x) is C`, `issubclass`, o
    `print` de uma classe e a classe como valor geral, com `type[C]`, a
    chamada, o atributo de classe e o `isinstance` com a classe vinda de
    uma variável. O objeto `Type` da classe entra aqui, no lugar do
    descritor `$Class` do item 32, e o item 46 o usa.
38. `__call__`, `__abs__`, `__int__`, `__float__`, `__pos__`,
    `__invert__`, `__index__`, `__round__`, `__delitem__`, `__reversed__`,
    `__lshift__`, `__rshift__`, `__matmul__` e os refletidos, o `hash` e o `id` de
    identidade para uma classe sem `__eq__`, o endereço no `repr` padrão
    das classes do aluno e dos iteradores do prelude, e `NotImplemented`
    nos métodos de operador.
39. A classe genérica do aluno, com `class C[T]`, `TypeVar` e `Generic`.
    Feito em 25/dez/2026, na onda A do
    [plano 016](done/016-generic-functions-and-classes.md). O que falta do
    `type[T]` está no `PENDING.md`.
40. A classe dentro de função e a classe dentro de classe.
41. O `...` como corpo de um método, de um `Protocol`, de um `overload` e
    de um método abstrato. O módulo `abc`, com `ABC`, `abstractmethod` e o
    `TypeError: Can't instantiate abstract class Forma without an
    implementation for abstract method 'area'`. O módulo entra no
    `AVAILABLE_MODULES` de `engine/src/checker.rs`. O `from __future__
    import annotations` saiu em 8/dez, porque as anotações seguem o 3.14.
42. A herança múltipla em que só uma base tem campos, pelo nó
    `Implements`, com a ordem C3 que o `ty` calcula.
    Substituído pela herança múltipla do plano do modelo de objeto.

**7g. Funções**

43. Um builtin, um método e um método ligado como valor, como `key=len`,
    `str.lower` e `f = obj.m`, um valor de função cujos parâmetros têm
    outra `Rep`, o `print`, o `repr`, o `id` e o `hash` de uma função e
    de um método ligado, e um objeto com `__call__` como `Callable`.
44. `*args`, `**kwargs`, o `/`, a chamada com `*xs` e `**d`, o
    default num `lambda` e num `def` interno,
    tudo pela ligação de argumentos da seção "Argumentos nomeados", no
    aluno e no prelude, com a cópia por forma da chamada da seção
    "Funções com `*args`". O `print` com `sep`, `end`, `flush` e
    `sep=None` e `end=None` vem em seguida, escrito no prelude, e o portão
    é o tempo do `print` de hoje, medido nos dois modos da opção de
    cópia.
44a. Os decoradores de função, com a mudança no `function_info` do fork
    para ler a função do `def` antes dos decoradores. Decidido em
    2/dez/2026, porque o pygments não os usa.
45. `nonlocal`.

**7h. Exceções**

A parte tem quatro etapas, cada uma com o seu portão.

46. As exceções viram classes do prelude, sem sintaxe nova. O portão é o
    traceback e o relatório dos doctests iguais, byte a byte, aos de
    hoje.
47. `try` com `except`, `except E as e`, `except (A, B)`, `except:` e
    `else`, `raise` de uma classe e de um objeto e o `raise` sozinho, a
    classe de exceção do aluno com campos, métodos e `__str__`, a
    exceção como valor, a chamada de um valor `type[E]` de exceção e o
    `RecursionError` capturável. Um teste
    captura o `RuntimeError` de um `dict` e de um `set` que mudam de
    tamanho num `for` e mostra que o erro se repete no iterador mesmo
    depois que o tamanho volta ao de antes, como no CPython. O item tem
    duas partes, a 47a com a exceção como valor e a classe do aluno, e a
    47b com o `try`.
48. `finally`, com `return`, `break` e `continue` dentro do `try` e do
    `finally`, `with` com várias expressões e entre parênteses, `del` de
    um nome, de um item e de uma fatia, e `exit()` e `quit()` com
    `SystemExit`. O `sort` e o `sort_key` de `sort.py` devolvem os itens
    à lista quando uma `key` ou uma comparação lança, porque hoje a
    deixam vazia, e o CPython a devolve com os itens. O `merge_lo` e o
    `merge_hi` devolvem à lista, num `finally`, a parte que está na área
    temporária. O local da saída de um `return` que devolve uma tupla
    por valor vira um local por campo.
49. `raise ... from ...`, `from None` e a mensagem de causa do
    traceback. O `__context__` e a mensagem de contexto vieram no item
    47. O `raise` sozinho passa a valer fora de um `except` e num
    `finally`. O `raise StopIteration` deixa de ser
    recusado, o `next()` de `map` e de `filter` passa a capturar o
    `StopIteration` da função, e a expressão geradora que um consumidor
    recebe na hora troca o `StopIteration` do corpo pelo `RuntimeError`
    da PEP 479.

**7i. O iterador do aluno**

50. O `__iter__` e o `__next__` do aluno, `iter` e `next` sobre eles, e
    os `Protocol` do aluno pelo mecanismo dos tipos estruturais.

**7j. Os módulos do programa**

51. `import m`, `from m import f`, `as`, `import` dentro de função, o
    pacote com `__init__.py` e o import relativo, com o programa inteiro
    num módulo wasm.
52. `__name__` e o `if __name__ == "__main__"`, que o módulo importado usa.
53. O corpo de cada módulo roda no primeiro import, na ordem do CPython,
    com a mensagem do import circular.
54. O traceback com o arquivo de cada módulo, e o nome qualificado de uma
    exceção de outro módulo, como `m.Erro: x`.

**7k. O checker**

55. Um diagnóstico para cada construção que fica de fora, e para cada
    recusa do compilador que não é de uma construção.
56. A lista do teste do item 1 vazia.

## O que fica de fora

| Item | Por quê |
|---|---|
| `eval`, `exec`, `compile`, `getattr`, `setattr`, `hasattr`, `delattr`, `globals`, `locals`, `vars`, `dir`, `__import__`, `type` com três argumentos, `__dict__` | o tipo do resultado é dinâmico, ou o resultado depende de um nome dado em tempo de execução |
| `str.format` com modelo que não é literal, com `.` ou `[]` num campo, e `format_map` | ler um atributo pelo nome é `getattr` |
| `async`, `await`, `async for`, `async with` | o spython não tem `asyncio` nem outro laço de eventos |
| `open` e os arquivos | o resultado é dinâmico, e o navegador não tem arquivos |
| `complex` | decisão 11 do plano do backend |
| `bytes`, `bytearray`, `memoryview`, `str.encode`, `int.to_bytes`, `int.from_bytes` | pedem um tipo novo, sem uso para o aluno |
| metaclasse, `__new__`, `__init_subclass__`, `__getattr__`, `__getattribute__`, `__setattr__`, `__delattr__`, descritor além de `property`, `__slots__`, `__del__` | mudam o significado de um atributo ou da criação de um objeto enquanto o programa roda |
| `del obj.attr`, e a escrita pela classe num atributo sem `ClassVar`, como `C.n = 7` | o campo do struct existe sempre |
| um campo que a subclasse redeclara com outro tipo | um campo mutável não muda de tipo num subtipo |
| `super(C, self)` com argumentos | `super()` cobre o caso comum |
| `except*`, `ExceptionGroup`, `add_note` | sem uso para o aluno |
| `__annotations__` e `annotationlib` | as anotações seguem a PEP 649, e o compilador não as avalia, como o CPython 3.14 e o interpretador do spython; um `map[float]` numa anotação do módulo roda, onde o 3.13 lança `TypeError` |
| `e.args`, `StopIteration.value`, `asdict`, `astuple`, `fields` | o `ty` lhes dá um tipo com `Any`, e o `dynamic-type` os recusa |
| a função com `yield`, `yield from` e a expressão geradora como valor | ficam para o fim do plano do backend, na seção "Geradores, para o fim" |
| o `reversed` e o `for` pelo protocolo de `__len__` e `__getitem__`, `__trunc__`, `__floor__`, `__ceil__` e `__divmod__` | o caminho comum tem `__reversed__`, `__iter__`, `int`, `math.floor` e `divmod` de números |
| o `NotImplemented` fora do `return` de um método de operador, e a chamada direta de um método de operador que pode dá-lo | o checker tipa a chamada pelo resultado declarado, e o valor pode ser o singleton |
| o `id` de um `int`, um `float`, um `bool`, `None`, um `str`, uma tupla, um `frozenset`, um `range` ou um `object` | o CPython compartilha esses objetos por caches e constantes, e o compilador não os guarda num objeto |
| um Enum com valores de tipos diferentes | cada membro pediria um valor uniforme, sem uso para o aluno |
| a herança múltipla com campos em mais de uma base | um struct do WasmGC tem um supertipo só |
| a chamada de um `NamedTuple` e de um `TypedDict` por um valor de classe, `type()` de um `TypedDict`, `__bases__`, `__mro__` e `__subclasses__()` | o `NamedTuple` e o `TypedDict` não são classes com id, e a lista de bases dependeria de uma metaclasse |

## Desenho

### Tuplas

Uma tupla de tamanho fixo é uma classe gerada pelo compilador, uma por
lista de `Rep`, com campos imutáveis. Assim ela é um `Rep::Object` como
outro, e ganha de graça o `ObjectOrNone`, a criação, a leitura de campo, o
`isinstance` e o lugar no despacho uniforme do `print`, do `==` e do
`hash`. O `repr`, o `==`, a ordem e o `hash` são funções geradas, como as
da dataclass, porque o prelude em Python não escreve uma função para um
número qualquer de campos. O `hash` segue o `tuplehash` do CPython 3.13,
que a IR já tem em `HashTuple`. A chave da classe gerada é a própria
lista de `Rep`, e não um nome impresso. O backend do Gleam guardava as
funções geradas pelo nome impresso do tipo e juntou dois `Color` de
módulos diferentes.

A ordem acha o primeiro item diferente pela identidade e depois pelo
`==`, como o `PyObject_RichCompareBool`, e só então compara com `<`. A
lista do prelude já faz assim. Com `n = math.nan`, `(n, 1) < (n, 2)` dá
`True` no CPython, e o teste de `nan` usa dois `float("nan")`.

Uma tupla de tamanho variável, `tuple[T, ...]`, é uma cópia da classe
genérica `Tuple[T]` do prelúdio, em Python sobre `Array[T]`, como a
lista é uma cópia de `List[T]`. As operações dela ficam em Python. A
coerção de uma tupla fixa para uma variável, como de `tuple[int, int]`
para `tuple[int, ...]`, copia os itens, e a sondagem S2 mede se uma
tupla fixa de itens iguais deveria ser a tupla variável.

O índice variável numa tupla fixa chama uma função gerada que escolhe o
campo, com a `Rep` da união dos itens. O desempacotamento avalia o lado
direito inteiro e depois atribui os alvos da esquerda para a direita, e
assim `i, xs[i] = 2, 9` escreve em `xs[2]`. O de um iterador consome um
item além do esperado para dar o erro. As mensagens são as do 3.13, como
`too many values to unpack (expected 2)`, sem o "got".

### O formato

Como no CPython, o formato é uma `str` que o `format.py` do prelude lê
cada vez que o programa formata um valor, seja ele constante, como `.2f`,
ou feito de campos, como `{x:{w}}`. O leitor é um só, e os erros são os
do CPython em todo caso. O compilador só escolhe a função pelo tipo do
valor, e um objeto chama o `__format__` da sua classe por um slot. O
alinhamento, o preenchimento, o sinal, o agrupamento e as bases de `int`
ficam em Python. Os dígitos de `float` com precisão vêm do builtin
`f64_digits`, sobre o `exact()` do `round.rs`, que arredonda o empate para
o par como o `_Py_dg_dtoa`.

O modelo literal de `str.format` dá ao compilador os nomes dos campos, e o
compilador o lê como o `build_string` do CPython. Cada argumento roda uma
vez, antes do modelo. Um modelo que o CPython não lê, ou um campo sem o
seu argumento, lança o erro do CPython no campo onde o CPython o encontra.

Os casos que o teste cobre são do CPython. Um `bool` com formato não
vazio se formata como `int`. Um formato vazio chama `__format__('')`, e
não `__str__`. `f"{x=}"` usa o `repr`, e `f"{x=:5}"` usa o formato. Um
objeto sem `__format__` com formato não vazio lança `TypeError`.

O `%` de `str` tem regras próprias. `"%d" % 3.7` dá `'3'`, enquanto
`format(3.7, "d")` lança `ValueError`, e um valor `object` que guarda uma
tupla é desempacotado. Por isso o `%` tem o seu leitor e as suas
conversões, e divide com o formato só os dígitos. O `percent.py` do
prelude lê o modelo cada vez que o programa roda, literal ou não, como o
`PyUnicode_Format` do CPython. O compilador só escolhe, pelo tipo do
operando da direita, como os argumentos chegam ao leitor. Uma tupla dá
cada item com o seu tipo, um `dict` dá o valor de cada chave, e qualquer
outro valor é o argumento único. As mensagens são as do CPython, como
`not enough arguments for format string` e `not all arguments converted
during string formatting`.

### A iteração do prelude

O prelude já itera um `dict` por um protocolo interno: `DictIter.next()`
devolve `bool` e `key()` e `value()` leem o item. A proposta generaliza
esse protocolo. Todo iterador do prelude tem `next() -> tuple[bool, T]`,
que devolve `True` e o item, ou `False` no fim, e o `for` o chama sem
exceção nenhuma. A tupla volta por valor, sem objeto no heap, como diz a
seção "O item 22", e o par de `items()`, de `enumerate` e de `zip`
também. O `__next__` público de um iterador do prelude é
escrito em Python sobre o `next()`, e lança `StopIteration` no fim.

O `next()` de `map` e de `filter` chama código do aluno. Um
`StopIteration` lançado pela função do aluno termina o laço em silêncio no
CPython, e por isso esse `next()` o captura e devolve `False`. O `map`
não termina com isso, e o `for` seguinte continua do próximo item. O
`next(m)` sem default relança o mesmo `StopIteration`, com a mensagem que
a função lhe deu. Até a parte 7h, ninguém lança `StopIteration`, e o
compilador recusa o `raise StopIteration` do aluno.

O adaptador do iterador do aluno é um `try` com `except StopIteration`
do prelude, que devolve `False` de dentro do `except`. Esse `return`
restaura o global da exceção tratada, como toda saída de uma função com
`try`. Sem isso, uma exceção lançada depois do laço teria o
`StopIteration` como `__context__`, e o traceback o mostraria com
"During handling of the above exception", o que o CPython não faz.

O `for` sobre um `str`, um `range`, uma lista e uma tupla não muda e
continua com o índice. O laço sobre uma lista lê o tamanho a cada volta,
como o iterador de lista do CPython. O iterador da lista serve a
`enumerate`, a `zip` e a `iter`, e um `enumerate(xs)` chama direto o
`next()` da classe `enumerate` do prelude. O `zip` para no primeiro argumento que
termina, sem avançar os seguintes, e o item já tirado dos anteriores se
perde. Os iteradores herdam de uma base `Iter[T]`, como diz a seção "O
item 23". As views são vivas, e a mudança do `dict` durante a iteração por
uma view dá as mesmas mensagens do `DictIter`.

### Os tipos estruturais

`Iterable[T]`, `Iterator[T]`, `Sequence[T]`, `Mapping[K, V]`, um
`Protocol` do aluno e uma base sem campos não são o tipo wasm dos valores
que os satisfazem, porque um struct do WasmGC tem um supertipo só, e a
base com campos o ocupa. Um valor deles tem a forma uniforme. A chamada
de um método dele é um `Dispatch`, e o `isinstance` é um `Implements`, os
dois da abstração de despacho da seção "Classes".

O compilador vê o programa inteiro e sabe que classes satisfazem cada
`Protocol` e cada `Iterable[T]`, mesmo sem declaração, e essa lista não
sai das coerções, porque `Iterable[int]`, `object` e `int | str` têm a
mesma `Rep::Uniform`. Ela cobre cada classe, cada cópia do prelude e cada
tupla. Com o id de classe, o `Implements` é um bit numa tabela
constante indexada pelo id, e a chamada é um `br_table` sobre o id. Os
dois custam o mesmo com qualquer número de classes. A ordem em pré-ordem
não serve aqui, porque a herança múltipla forma um grafo. Os valores sem
id, que são o `str` e os números, passam por testes antes. A lista é uma
cópia da classe `List` e tem o id como qualquer classe. Um tipo
cujo item tem outra `Rep`, como uma `list[int]` num `Iterable[int |
None]`, guarda o próprio objeto, e o braço da chamada converte o item,
como diz a seção "O item 24".

Um passo sobre um `Iterator[T]` faz um despacho só, que devolve o `bool`
e o item juntos.

### A lista como classe do prelude

Uma `list[T]` é um objeto da cópia de `List[T]`, uma classe de `list.py`,
como um `dict[K, V]` é um objeto de `Dict` e um `set[T]` um objeto de
`Set`. A classe tem dois campos, `items: Array[T]` e `length: int`, e os
métodos com os nomes do typeshed, mais `__len__`, `__getitem__`,
`__setitem__`, `__contains__`, `__eq__`, `__repr__`, `__add__` e o
iterador da seção "A iteração do prelude". Assim a lista entra no
`print`, no `==`, no `isinstance`, no despacho e no id de classe pelo
caminho de qualquer objeto, e a `Rep::ListOrNone` dá lugar à
`Rep::ObjectOrNone`.

O que fica nativo é o `Array[T]` de `intrinsics.pyi`, um array mutável do
WasmGC com tamanho fixo, com `array_new`, `array_len`, `array_get`,
`array_set`, `array_copy` e uma intrínseca que solta as referências de um
trecho. O `ty` deduz o `T` de `array_new` numa variável anotada, como `a:
Array[T] = array_new(n)`, e não numa atribuição direta a um campo. `Dict`,
`Set`, a ordenação e os consumidores do prelude usam o `Array` direto. O
compilador ainda sabe três nomes da classe, como já sabe o `done` de `Dict`
e de `Set`. São eles o método que recebe os itens de uma literal, os
métodos da fatia e o iterador do `for`.

A medida de 14/nov/2026, no deno 2.9.6 com o V8 15.0, comparou `xs[i]` e
`xs[i] = v` escritos direto com a chamada a uma função do prelude que faz
o mesmo. No Turbofan, o V8 embute a chamada e o custo some. No Liftoff,
onde fica uma função chamada uma vez só, a chamada custa 26%. O
`wasm-opt -O3` embute a função, mas não recupera esses 26% no Liftoff, e
deixa o código direto 15% mais lento. A mesma medida achou que o laço
quente de uma função chamada uma vez roda cerca de quatro vezes mais
devagar no Liftoff que no Turbofan, porque o V8 não troca o nível de uma
função wasm no meio da execução. Esse custo vale para qualquer programa,
com ou sem a classe `List`, e fica em aberto.

A troca vai em passos que deixam os testes passando:

1. O `Array[T]` e as suas intrínsecas, com uma intrínseca provisória que
   dá o array dos itens de uma lista nativa.
2. `Dict` e `Set` guardam a tabela e as entradas em `Array`.
3. A ordenação e os consumidores leem os itens pelo `Array`.
4. A classe `List[T]` e a troca de `list[T]` para ela, com a remoção da
   `Rep::List`, da `Rep::ListOrNone` e do código da lista nativa.

### Classes

A lowering decide que corpos são possíveis em cada ponto, pelo RTA, pela
busca de métodos na hierarquia, pela ordem C3 e pelas cópias por classe.
Ela não decide como o programa escolhe o corpo em tempo de execução. A IR
diz a intenção com quatro nós:

- `Dispatch { objeto, braços }` chama o corpo da classe exata do objeto,
  e serve à chamada de método e ao `print`, ao `repr`, ao `==` e ao
  `hash` de um valor uniforme;
- `IsInstance { valor, classe }`, que já existe, serve ao `isinstance` e
  ao `except`;
- `Implements { valor, tipo }` serve a um `Protocol`, a `Iterable`, a
  `Sequence`, a `Mapping` e à base sem campos;
- `type(x)` é uma função tardia sobre o objeto `Type` da classe, como diz
  a seção "O item 37".

O módulo do emissor `emit/dispatch.rs` guarda o mecanismo, junto com o
cabeçalho do objeto em `emit/layout.rs`. O mecanismo é um só, o id de
classe, como diz a seção "O item 32". Com um braço só, a chamada é
direta, sem teste. Trocar de mecanismo mexe nesse módulo e no
cabeçalho, sem tocar na lowering nem na IR.

O id de classe é um campo `i32` imutável numa raiz `$Obj`, de que todo
struct de classe descende, numerado em pré-ordem na árvore das bases. O
`Switch` é um `br_table` sobre o id que leva aos braços. O `IsInstance`
é o intervalo `lo <= id <= hi` da classe. O braço faz `ref.cast` para o tipo exato `final` da
classe. O plano da fatia 6 mediu a vtable, que perdeu em todos os casos,
de 15% a 50%, porque o V8 só põe em linha um `call_ref` quase
monomórfico. Ela fica como alternativa que o módulo pode adotar se uma
medida futura a favorecer.

Cada classe usada como valor ganha um objeto da classe `Type` do
prelude, um global imutável com o nome qualificado e o intervalo do id,
como diz a seção "O item 37". `type(x) is C` vira um `ref.eq` contra o
global de `C`. O jwonder guarda o objeto da classe do mesmo jeito. Uma
classe local tem o
nome `f.<locals>.Local`, como o CPython escreve no traceback e no
`print`.

A cópia do método por classe instanciada, que o `cls` e o `super()`
pedem, é o braço dessa classe no `Dispatch`, e o `super()` dentro de uma
base sem campos segue a ordem C3 da classe exata.

A classe como valor é a referência ao seu objeto `Type`. A chamada por
um valor de classe despacha pelo id que o objeto guarda, e cada braço
liga os argumentos ao `__init__` da sua classe, com o `TypeError` do
CPython quando a ligação falha. O `isinstance` contra uma classe vinda
de uma variável compara o id do objeto com o intervalo que o objeto
`Type` guarda, em tempo constante. O
jwonder mediu como gargalo a alternativa de subir pelas bases. O hash de uma
classe é o de identidade, e a ordem de um `set` de classes entra nas
divergências declaradas.

Um atributo sem anotação no corpo vira campo com o tipo que o `ty` lhe dá
em `instance_attributes`. Um atributo comum com valor no corpo, como
`saldo: float = 0.0`, é para o `ty` um atributo de instância com default.
Ele vira campo, iniciado com o valor antes do `__init__`. A análise de
atribuição definida da fatia 6 vale para os dois.

Um atributo com `ClassVar` vira um global por classe que o define. A
leitura pela instância ou por `self` despacha pela classe exata, porque
uma subclasse pode redefinir o valor. O mesmo vale para um
`@classmethod`. A chamada `C.m()` usa a cópia de `C`, e a chamada por uma
instância ou por `self` despacha pela classe exata do objeto, com uma
cópia do método por classe instanciada.

Um método de operador que pode devolver `NotImplemented` ganha um
resultado uniforme, com um singleton para `NotImplemented`. O ponto de
chamada testa o singleton e segue as regras do CPython. O refletido de
uma subclasse vem antes, o `!=` sai do `__eq__`, o `==` cai na identidade,
e o `__iadd__` cai no `__add__`.

O `hash`, o `id` e o endereço do `repr` padrão vêm de um campo `i32`
de identidade, como o `$monitor` do jwonder. O campo fica no `$Obj`,
logo depois do id da classe, em todo objeto de um programa que pede a
identidade em algum ponto, como diz a seção "O item 38". O campo começa
com 0 e recebe o número seguinte de um contador global no primeiro uso,
e criar o objeto custa só gravar o 0. Uma função do módulo é um global
constante e tem o número fixo na compilação, e só uma `lambda` ou uma
função local leva o campo.

O `print` escreve o endereço como o CPython, em `<__main__.C object at
0x10>`, `<function f at 0x...>`, `<function f.<locals>.g at
0x...>` e `<bound method C.m of <__main__.C object at 0x...>>`, e
`hex(id(c))` dá o mesmo número que o `print(c)`. Os iteradores do
prelude seguem a mesma regra, porque o `__repr__` deles, escrito em
Python, chama a intrínseca do `repr` padrão. Assim `print(enumerate(xs))`
escreve `<enumerate object at 0x...>`, e o mesmo vale para `map`,
`filter`, `zip`, `reversed` e os iteradores de lista, `range`, `dict` e
`set`. Até esse item, o `repr` deles e o das classes do aluno saem sem
endereço. O número difere do
CPython, que também não o fixa entre duas execuções, e os testes trocam
`0x[0-9a-f]+` por um marcador nas duas saídas. A ordem de um `set` de
objetos com hash de identidade é a mesma em quase toda execução do
CPython e outra no spython, e entra na lista das divergências
declaradas.

Uma dataclass compara pela identidade, depois pela classe exata e depois
campo a campo, e a ordem entre duas classes diferentes lança `TypeError`.
O Enum segue o CPython no `hash` de um membro, que é o `hash` do nome, e
no `IntEnum`, que é o do valor. As mensagens de `Cor(5)`, `Cor["Z"]` e do
campo `frozen` mostram quadros do `enum.py` e do `dataclasses.py`, que o
compilador imita como o `cpython/dataclasses.rs` já faz.

### Funções como valores

Um builtin, um método de `str` e um método ligado viram valor por uma
função adaptadora, gerada por uso, que tem a assinatura do tipo de
função esperado. A mesma adaptadora converte os parâmetros quando a `Rep`
difere, como `def f(x: object)` onde se espera `Callable[[int], int]`.

### Argumentos nomeados

Uma chamada tem um único caminho, seja ela de uma função do aluno, de
uma função do prelude ou de um método de `str` e de `list`. O `ty` liga
cada argumento a um parâmetro da assinatura que ele conhece, a do `def`
do aluno ou a do typeshed, e o compilador usa essa ligação para pôr os
argumentos na ordem dos parâmetros, completar os defaults e manter a
ordem de avaliação. A função do aluno já é chamada assim. O método do
prelude passa a ser chamado assim também, e por isso o `def` do prelude
tem os mesmos nomes de parâmetro que o typeshed. Um teste compara as
duas assinaturas. O parâmetro só posicional do typeshed fica certo sem
código a mais, porque o checker recusa `s.count("a", start=1)` como o
CPython recusa.

O builtin que dá para escrever em Python, como `print`, `sorted`, `min`
e `max`, vai para o prelude e ganha o mesmo caminho. Quanto menos o
compilador souber de um builtin, melhor, porque o prelude passa a
exercitar o que o programa do aluno também usa. O que fica em
Rust, como `int(x, base=)` e `math.isclose`, lê os argumentos da mesma
ligação do `ty`, e não compara nomes no AST.

### Funções com `*args`

Uma função com `*args: T` recebe uma tupla, e um `T` como `object` pede
uma caixa para cada valor e a escolha do método pelo tipo em tempo de
execução. Quando a chamada tem o número de argumentos e a `Rep` de cada
um conhecidos, o compilador faz uma cópia da função para essa forma, como
já faz com as classes genéricas do prelude. Na cópia, o `*args` vira
parâmetros, a caixa some e o despacho fica estático. A cópia vale para
toda função com `*args`, do aluno e do prelude. A chamada com `*xs` de
tamanho desconhecido usa a função sem cópia.

A cópia é uma opção do compilador, ligada por padrão, e a outra escolha
é o despacho dinâmico, sempre pela função sem cópia. `compiler::compile`
recebe as opções numa estrutura, e a CLI não mostra a escolha ao aluno.
A cópia deixa o código mais rápido e o módulo maior, e o despacho
dinâmico deixa o módulo menor e a compilação mais rápida, o que pode
servir ao REPL e ao navegador. As sondas e o corpus rodam nos dois modos
e têm de dar a mesma saída, e assim a função sem cópia continua testada
mesmo quando quase nenhuma chamada a usa. A opção cobre só as funções
com `*args`. As cópias por tipo das classes genéricas do prelude ficam
fora, porque elas não têm uma versão uniforme.

O `print` do prelude é o caso que mede a cópia. Ele escreve o `sep`, o
valor e o `end` por uma intrínseca, uma parte por vez, como o
`builtin_print` do CPython faz com o `write` do arquivo. O `file=` com um
objeto que tem `write` entra quando houver um destino além da saída
padrão, e não muda o compilador.

### Exceções como objetos

Hoje a exceção é um `$Exc` com a classe, um `str` opcional e o
traceback, e a classe é um `$Class` com o nome e a base, montado da
tabela de `cpython/exception.rs`. O `raise` aceita só uma classe builtin,
com no máximo um argumento.

`BaseException` e a hierarquia builtin viram classes do prelude, em
Python, num `exceptions.py`. A raiz é uma classe escondida, `Raisable`,
que guarda `args` e define `__str__` e `__repr__` como o CPython.
`BaseException` e a classe `spython` dos limites descendem dela, e
`BaseException` guarda `__cause__`, `__context__` e
`__suppress_context__`. O traceback é um campo que o layout acrescenta
a toda classe que descende de `Raisable`, como diz a seção "O item 46".
A classe do aluno estende uma delas como estende qualquer classe.

O runtime em Rust lança umas 25 classes builtin, como `IndexError` e a
família de `OSError` do `print`, sem passar pela lowering. Por isso o
`Program` leva o `ClassId` e o construtor de cada classe que o emissor
pode lançar, como o `set_class_strs` já leva funções, e essas classes
contam sempre como instanciadas. Sem isso, um `except Exception as e:
print(e)` sobre um `ZeroDivisionError` cairia num slot `unreachable`. A
lista dessas classes sai da mesma tabela que o emissor usa para lançar, e
não de uma segunda lista, porque uma lista fora de sincronia dá um trap e
não só um módulo maior. O jwonder semeia a alcançabilidade assim. O
escritor do traceback e o `caught` dos doctests chamam uma função do
prelude, `last_line(e)`, que escreve o nome e o `str(e)`. O item 47
acrescenta o `<exception str() failed>` do CPython, o item 40 acrescenta
o `__qualname__` e o item 54 acrescenta o módulo ao nome.

O `New` de uma classe de exceção preenche `args` com os argumentos
posicionais da chamada, antes do `__init__`, como o `BaseException_new`
do CPython. Assim `E(5)` com um `__init__` que não chama
`super().__init__` tem `args == (5,)`, e `E(x=1)` tem `args == ()`.

O `except E` é o mesmo `IsInstance` de uma classe do aluno, que o
módulo de despacho resolve pela cadeia dos tipos exatos ou pelo intervalo
do id, sem percorrer as bases dos descritores. O jwonder mediu esse
percurso como um gargalo. O `except:` testa `BaseException`, e assim o
Stop e o estouro de 31 bits continuam fora do alcance dele.

A tag continua uma só, com a exceção como carga, porque uma tag não tem
subtipos e não responderia a `except Exception`. Relançar é lançar o
mesmo objeto de novo na mesma tag, sem `exnref` e sem `throw_ref`.

O `try` vira um `try_table` que captura a tag das exceções. O quadro da
função que captura entra no traceback na captura, como no CPython. Um
`raise` sozinho, um `except` que não casa e um `finally` que relança não
acrescentam o quadro de novo, porque saltam para o destino do
relançamento sem passar por outra captura, como diz a seção "O item 47". Um `raise e` acrescenta, e assim o traceback guardado cresce a
cada `raise e`, como no CPython.

O handler testa as classes de cada `except` em ordem, liga o nome do
`as`, roda o corpo e apaga o nome no fim. Uma leitura depois dá o
`NameError` no módulo e o `UnboundLocalError` na função. O `finally` tem
uma cópia só do corpo. Cada saída do `try`, que pode ser o fim normal, um
`return`, um `break`, um `continue` ou uma exceção, guarda o seu número
num local e salta para o `finally`, e depois dele um `br_table` continua
pela saída guardada. O valor do `return` é avaliado antes do `finally`.
Um `return`, um `break` ou um `continue` dentro do `finally` troca a
saída guardada e descarta a exceção. O `leave` de um `return` vai para
depois do `finally`, para que um `finally` que lança não tire 1 do
contador de profundidade duas vezes.

O contador de profundidade já volta ao valor certo na captura, porque o
`reraise` tira 1 por quadro desenrolado. A pilha do `DuringRepr` não
volta, e o `try` guarda o topo dela na entrada e o restaura na captura.
Sem isso, um `__repr__` que lança e é capturado faria o `repr` seguinte
escrever `...`.

O `__context__` vem de um global com a exceção que um `except` ou um
`finally` está tratando. Todo lançamento o preenche, inclusive o do
runtime em Rust e o de uma função chamada que não tem `try`, com o corte
de ciclo do CPython. Um `raise` sozinho sem exceção tratada lança
`RuntimeError: No active exception to reraise`. Só a função com `try`
salva e restaura o global. O escritor do traceback percorre `__cause__` e
`__context__`, com as duas mensagens do CPython.

O `with` chama `__enter__` e `__exit__` como um `try` com
`finally`, com três diferenças. Um resultado verdadeiro de `__exit__`
suprime a exceção. Uma exceção dentro de `__exit__` tem a do corpo como
`__context__`. E o quadro de `__exit__` aponta para a linha do `with`,
com as marcas sob a expressão do contexto. O aluno anota os parâmetros de
`__exit__` com `object`, porque o spython não tem o módulo `types`. O
`with a, b:` e a forma entre parênteses encaixam um `with` no outro, como
no CPython. O `contextlib` fica para quando os geradores vierem, porque o
`@contextmanager` é um gerador.

`exit()` lança `SystemExit(None)`, que termina o programa com 0.
`exit(n)` termina com `n % 256`, e `exit("msg")` escreve a mensagem no
stderr e termina com 1. `except Exception` não captura o `SystemExit`, e
o `finally` roda.

Com o `except`, uma exceção no meio de uma mudança do `sort.py`, do
`set.py` ou do `dict.py`, lançada por um `__eq__` ou por uma chave do
aluno, passa a ser visível. A etapa 47 revê esses três arquivos.

### `match`

O `match` vira uma cadeia de testes, sem tabela. O sujeito é avaliado uma
vez. O padrão de classe usa o `isinstance` e o `__match_args__` que o
`class_info` do fork já dá, sem os campos `kw_only` e `init=False`. O
padrão de sequência aceita lista, tupla e `range`, e não `str`, testa o
tamanho e lê os itens. O padrão de mapeamento testa `in` e lê os valores,
e `case {}` casa com qualquer `dict`. O padrão de valor usa `==`, e
`None`, `True` e `False` usam `is`. Por isso `case 1` casa com `True` e
com `1.0`, e `case float()` não casa com um `int`.

Um `case A() | B():` gera o corpo uma vez só, e cada alternativa salta
para ele. O backend do Gleam repete o corpo para cada alternativa, e a
revisão dele aponta o crescimento do módulo. Um padrão que falha no meio
não liga nenhum nome. Os nomes de um padrão
que casa são ligados antes da guarda. As mensagens de erro do padrão de
classe são as do CPython, como `P() accepts 1 positional sub-pattern (2
given)`. O tipo de cada nome dentro de um `case` vem do estreitamento do
`ty`.

### Os módulos do programa

O programa inteiro continua num módulo wasm até o REPL. Cada módulo
Python tem os seus globais, o seu `__name__` e uma função com o corpo, que
roda no primeiro import e marca o módulo como carregado. As classes e as
funções já são identificadas pelo arquivo e pelo intervalo, e isso não
muda. O `__name__` sai da fase do REPL e entra aqui, porque um módulo
importado usa o `if __name__ == "__main__"`.

## Sondagens

Quatro medidas decidem o desenho antes do código.

- **S1.** O custo de lançar e capturar uma exceção no V8, por laço,
  contra o `next() -> bool`. Ela decide se o iterador do aluno pode
  terminar com o `StopIteration` lançado pelo adaptador.
- **S2.** O tamanho do módulo e o tempo de uma tupla fixa como classe
  gerada, contra um array, num programa com dez formas de tupla.
- **S3.** O tempo de uma chamada de método e de um `isinstance` no V8
  pela cadeia e pelo id, com 16, 32, 64 e 128 corpos, além dos até 16
  que o plano da fatia 6 mediu, e o de um `Implements` sobre uma lista.
  Ela decide o limite entre a cadeia e o id e se a lista ganha o id.
- **S4.** A profundidade que a pilha do V8 aguenta no navegador, com o
  quadro de uma função com trinta locais, para saber se 1000 quadros
  cabem e o `RecursionError` pode ser capturado lá. O sgleam mediu que o
  Node esgota a pilha entre 8000 e 9000 chamadas de uma função pequena.
  O limite dele conta chamadas e o motor conta bytes, e por isso uma
  função com muitos locais estoura antes do limite.

O laço medido em S1 e S3 fica numa função chamada várias vezes, e não no
corpo do módulo. O primeiro nível do V8 não troca para o código otimizado
no meio de um laço, e o jwonder mediu que um laço no `main` mede só esse
nível.

### O resultado da S1

A S1 foi medida no deno 2.9, com o V8 15.0, num módulo escrito à mão. O
laço percorre um iterador sobre um array e soma os itens. Cada forma e
cada tamanho rodam num processo novo do deno, porque uma instância nova
divide com as outras o código compilado do módulo e o que o V8 aprendeu
sobre ele. O tempo é o melhor de 12 execuções, e a tabela traz o menor
de três processos, em nanossegundos por laço completo.

| itens | `next()` e `item()` | `try` na chamada | `try` na chamada, um só `StopIteration` | `try` fora do laço | `try` fora do laço, um só `StopIteration` |
|---:|---:|---:|---:|---:|---:|
| 0 | 3 | 237 | 220 | 236 | 226 |
| 1 | 2 | 240 | 237 | 230 | 216 |
| 4 | 5 | 219 | 219 | 225 | 238 |
| 16 | 30 | 257 | 240 | 254 | 252 |
| 100 | 227 | 333 | 332 | 300 | 298 |
| 1000 | 2194 | 1103 | 1203 | 1184 | 1204 |

O fim de um laço por exceção custa cerca de 230 ns, onde quer que o
`try_table` fique. Entrar num `try_table` não custa nada no V8, e o
preço é o `throw` e o desempilhamento. Um `StopIteration` novo a cada
fim custa o mesmo que um objeto único. Um laço de 4 itens fica 40 vezes
mais caro, e um laço interno paga esse preço uma vez por volta do laço
de fora. O `try` em volta do laço inteiro ainda pegaria um
`StopIteration` lançado pelo corpo do `for`, que no Python escapa, e
precisaria de uma marca escrita a cada volta para separar os dois casos.

Por item, o `__next__` sai mais barato, com cerca de 1,1 ns contra 2,3.
O V8 desenrola o laço que só sai por exceção e não desenrola o outro, e
com `--no-wasm-loop-unrolling` as duas formas ficam entre 2,3 e 2,8 ns. O
mesmo laço escrito sem as duas chamadas leva 0,9 ns por item. O corpo de
um `for` de verdade já passa do tamanho que o V8 desenrola.

A medida confirma a decisão 3. Os iteradores do prelude implementam
`next() -> tuple[bool, T]`, como diz a seção "O item 22", e o `__next__`
público fica numa base comum, escrito uma vez sobre o `next()`.

### O item 22

O `next()` de um iterador do prelude devolve uma tupla, `(True, item)`
ou `(False, unset())`, como o `Option<T>` do Rust, que é a tag e o
conteúdo lado a lado, sem alocação. Hoje uma tupla é um struct no heap, e
o item 22 a devolve por valor, como vários resultados do wasm. A
otimização é geral e vale também para o programa do aluno, num `return
a, b` lido por `x, y = f()`.

#### As medidas

As medidas são do deno 2.9, com o V8 15.0, em módulos escritos à mão,
com um processo do deno por forma, como a S1. Cada número é o menor de
três processos, e cada processo dá o melhor de 12 execuções. Os programas
ficam fora do repositório.

A primeira compara as formas do protocolo num laço de 1000 itens sobre
uma lista, em nanossegundos por item. O iterador guarda a lista, que
guarda o array e o tamanho, como a classe `List` do prelude, e o corpo
do laço passa do tamanho que o V8 desenrola.

| forma | item `int` | item objeto |
|---|---:|---:|
| laço sobre o índice, o `for` de hoje sobre uma lista | 1,4 | 1,4 |
| `next() -> bool` e `item()`, que relê a posição | 2,4 | 2,5 |
| `next() -> bool` e `item()`, que lê o item guardado num campo | 2,3 | 2,7 |
| `next()` devolve um objeto `Some` novo, ou null | | 4,4 |
| `next()` devolve um `Some` só do iterador, ou null | | 2,9 |
| `next()` devolve o item, ou null | | 2,3 |
| `next()` devolve a flag e o item por valor | 2,2 | 2,3 |

A flag e o item por valor empatam com o melhor de cada caso, sem
tratamento à parte para o `None`, para um `int` ou para um item que pode
ser null. O V8 não elimina um objeto que não escapa, nem o iterador
criado logo antes do laço, que custa cerca de 5 ns por laço.

A segunda mede uma função que devolve uma tupla de dois itens,
desempacotada a cada volta de um laço, em nanossegundos por chamada. A
função pequena entra inline, e a grande não.

| função | item | struct, como hoje | por valor | por valor, e o struct montado na chamada |
|---|---|---:|---:|---:|
| pequena | `int` | 5,4 | 1,7 | 5,5 |
| grande | `int` | 11,1 | 8,3 | 11,1 |
| pequena | objeto novo | 17,1 | 10,2 | 17,0 |
| grande | objeto novo | 15,7 | 12,8 | 16,1 |

O retorno por valor tira a alocação da tupla, inline ou não. Montar o
struct no lugar da chamada custa o mesmo que hoje.

O `for` direto sobre uma lista e sobre uma tupla continua com o índice,
porque o iterador custa o objeto por laço. O iterador delas fica para o
`enumerate`, o `zip` e o `iter`, que precisam de um objeto.

#### A função que devolve por valor

Uma função devolve por valor quando o seu resultado é uma tupla de
tamanho fixo e cada `return` dela dá uma tupla nova. Uma tupla nova é
uma tupla escrita no `return`, o `Expr::New` da classe do resultado, ou
a chamada de outra função que devolve por valor a mesma classe. A
segunda regra cobre a função de despacho de um método, cujo corpo é
`return metodo(self, ...)`, e a recursão. Um passo sobre a IR, depois da
lowering, marca as funções. Ele começa com todas as candidatas e tira a
que tem um `return` de outra forma, até nada mudar.

Hoje um `return a, b` cujo literal tem um tipo diferente do declarado,
como `return False, None` numa função com `-> tuple[bool, str | None]`,
monta a tupla do literal e a passa por uma chamada de conversão. O
`return_` passa a montar o `Expr::New` da classe do resultado direto,
com cada item convertido para o rep do seu campo, e esse `return` também
dá uma tupla nova.

A regra é recursiva. Um campo cujo rep é uma tupla de tamanho fixo se
espalha quando, em cada `return`, o valor dele é uma tupla nova, e aí
cada campo dele vira um resultado. A descida faz do `unset()` de uma
tupla de tamanho fixo uma tupla nova do `unset()` de cada campo, que
conta como qualquer outra tupla nova. Assim `return
True, (k, v)` devolve três valores e nenhum struct. O passo guarda a
forma de cada função, quais campos se espalham. A chamada a outra função
que devolve por valor a mesma classe conta como tupla nova, e a forma de
quem chama fica só com os campos que as duas espalham. Assim um despacho
entre métodos de formas diferentes continua por valor. A forma só encolhe
a cada volta, até nada mudar. Os valores de uma chamada nunca dão uma
forma que espalha mais, e por isso o emissor só monta o struct de um
campo e nunca lê o campo de um struct.

Fica de fora a função que é o código de um valor, porque o tipo do
código vem do `FuncType`, que todas as funções do tipo dividem. Quem a
chama como valor passa pelo código do valor, que chama a função e monta
o struct. Um alias segue a função que ele chama.

No REPL, da fatia 10, o retorno por valor faz parte da assinatura da
função, e redefinir a função pode mudar o tipo dela. O REPL precisa
tratar isso quando compilar uma entrada por vez.

Uma tupla nova não tem outra referência, e por isso montá-la no lugar da
chamada dá o mesmo programa, com o mesmo `is`. Uma função com `return
self.par` não muda.

#### O emissor

O tipo da função tem um resultado por campo da classe, e por campo de
dentro de um campo espalhado, com o tipo de um local, que aceita null. O
`return` de uma tupla escrita empilha os campos, e o de uma chamada
empilha os resultados dela. A chamada em qualquer outro lugar guarda os
resultados em locais temporários e monta o struct, com os de dentro,
como hoje a função montaria. A moldura de uma função com `frame` é um
`try_table` sem resultado, de onde o `return` sai, e não muda.

#### O desempacotamento

Um passo sobre a IR de cada função troca uma variável que guarda uma
tupla por uma variável por campo. A variável entra quando cada
atribuição a ela é uma tupla nova e cada leitura é um `Expr::Field`
dela, sem marca de definida, sem célula e sem ser parâmetro. Uma
atribuição de uma chamada vira `Stmt::Spread`, que guarda cada resultado
na sua variável. É o caso da variável escondida do `x, y = f()`. Uma
variável do aluno lida só pelos campos também entra.

No nível do módulo, a variável escondida é um global, e o passo a troca
por um global escondido por campo. Nenhum nome do programa chega a ela,
e por isso nenhuma função a lê. Sem isso, um `for k in d:` no topo do
arquivo montaria dois structs por item, e ficaria pior que hoje. Um
global com nome, como `t = f()` no topo do arquivo, não entra, porque
outra função pode lê-lo inteiro.

O passo também segue a forma. Um campo espalhado fica numa variável por
campo de dentro quando toda atribuição à variável o espalha e toda
leitura dele desce até um campo de dentro, como `t[1][0]`. Um campo que
nenhuma leitura lê também fica espalhado, porque ninguém precisa do
struct. Se alguma leitura usa o campo inteiro, como `t[1]` depois de
`t = f()` com `f() -> tuple[int, tuple[int, int]]`, o `Stmt::Spread`
monta o struct desse campo uma vez, na atribuição, e a variável guarda
o struct. Assim duas leituras dão o
mesmo objeto, com o mesmo `is`, e o par custa a alocação que o CPython
também faz.

#### O protocolo no prelude

O `SetIter` e o `DictIter` ficam assim:

```python
def next(self) -> tuple[bool, T]:
    ...
    if i > mask:
        return False, unset()
    return True, array_get(s.keys, i)
```

O `DictIter.next()` devolve `tuple[bool, tuple[K, V]]`, com `return
True, (k, v)` e `return False, unset()`. O `for` sobre as chaves, os
valores ou os pares lê os campos de que precisa, e o `for k, v in
d.items()` não aloca nada. O `enumerate` e o `zip` do item 23 seguem a
mesma forma. O `for` vira
um `while` cujo teste é um `Stmt::Spread` seguido da flag.

O intrínseco `unset[T]() -> T` dá um valor válido do rep, para o item
que ninguém lê: `""` para `str`, 0, 0.0 e `False` para os escalares, e
null só onde o tipo do valor no wasm já aceita null. Assim o
desempacotamento, que copia todos os campos e lê um `str` com
`ref.as_non_null`, não para o programa no fim do laço, e montar o struct
de `(False, unset())` é sempre seguro. O `Expr::Unset` é o mesmo da
tentativa do campo, com o `""` para `str`.

#### Os detalhes

- O passo resolve o alias antes de decidir se a função devolve por
  valor, porque o alias divide os slots da função que ele chama.
- O `call` e o `copy_call` do emissor chamam o `gather` depois do
  `invoke`, que monta o struct. Toda chamada fora de um `return`, de um
  `Stmt::Spread` e de um `Stmt::Expr` passa por um dos dois.
- Um `Stmt::Spread` de um `Expr::New` avalia todos os campos antes de
  guardar o primeiro, e `t = (t[1], t[0])` troca os dois.
- O passo só troca uma atribuição com um alvo, com o rep exato da
  classe.
- Um campo de rep `None` não ganha variável nem resultado do wasm.
- A variável trocada mantém o `VarId` antigo no primeiro campo, e o resto
  da IR não muda.
- O passo percorre também os `Example` e os `Expr::Block`.
- Um `Stmt::Expr` com uma chamada que devolve por valor descarta cada
  resultado com um `drop`.

#### Os commits

1. `compiler: convert each item of a returned tuple to its field`
2. `compiler: return a new tuple as values of the wasm`
3. `compiler: keep a tuple variable read by its fields as one per field`
4. `compiler: spread a new tuple inside a returned tuple`
5. `compiler: give SetIter and DictIter next() -> tuple[bool, T]`, com o
   intrínseco `unset`, que só o protocolo usa

Cada um tem os seus testes. O 1 testa `return False, None` numa função
com `-> tuple[bool, str | None]`. O 2 testa o `is` de uma lista dentro
da tupla, porque o checker recusa o `is` entre tuplas, e a montagem do
struct numa lista, num `return` de despacho e numa recursão, uma função
do aluno que devolve uma tupla chamada direto e passada como `Callable`,
e `f()[0]`. O 3 testa uma variável lida por índice, que não entra, e o
desempacotamento no nível do módulo. O 4 testa `return True, (k, v)`
lido por `t[1][0]` e pelo par inteiro, com o `is` da lista dentro do
par, e um despacho entre métodos de formas diferentes. O 5 testa um
`for` até o fim sobre um `set[str]` e sobre o `.values()` de um
`dict[str, str]`, os mesmos laços no nível do módulo, e a mudança do
`dict` durante o laço.

### O item 23

O tipo que o checker dá a `enumerate(xs)` é `enumerate[int]`, e ele não
diz de onde os itens vêm. Uma variável desse tipo guarda um `enumerate`
sobre uma lista, sobre um `dict` ou sobre um `zip`. O `Iterator[T]`
uniforme só chega com o item 24 e o despacho do item 32. Até lá, o
objeto de `enumerate` precisa guardar o iterador da fonte com uma
`Rep` só.

#### A medida

A medida de 20/nov/2026, no deno 2.9.6 com o V8 15.0, comparou as
formas de guardar a fonte num laço `for i, x in enumerate(xs)` sobre
1000 `int`, em nanossegundos por item. Cada forma rodou num módulo
próprio de 73 KB, com o mesmo enchimento, e cada número é o menor de
três processos. A primeira coluna tem o laço numa função pequena, e a
segunda numa função grande.

| forma | função pequena | função grande |
|---|---:|---:|
| o iterador da lista guardado direto | 6,3 | 6,3 |
| uma base e a cadeia de `ref.test`, com 2 classes | 8,1 | 8,1 |
| uma base e a cadeia com 8 classes, a certa na primeira posição | 8,1 | 8,1 |
| uma base e a cadeia com 8 classes, a certa na última posição | 8,0 | 8,1 |
| uma base e o id de classe com `br_table` | 8,0 | 6,3 |
| uma base com a função `next` num campo, por `call_ref` | 6,3 | 6,3 |
| um `Callable` que devolve um par novo | 6,3 | 8,1 |
| a lista e a tupla alternadas, em qualquer forma com base | 8,0 a 8,1 | 8,0 a 8,3 |

A diferença vem do que o V8 embute, e não do teste da classe. O
orçamento de embutir cresce com o tamanho da função e do módulo. Num
módulo pequeno, a forma direta deu 4,6 ns, e o `Callable` deu 2,8 ns,
porque o V8 embutiu a chamada e eliminou o par. Nenhuma forma ganha em
todos os casos, e com mais de uma classe todas custam o mesmo. O
`Callable` varia mais, de 2,8 a 8,5 ns, e aloca o par quando o V8 não
embute a chamada.

#### O desenho

Todo iterador do prelude herda de `Iter[T]`, uma classe de
`iterators.py` com `next() -> tuple[bool, T]`. O `enumerate`, o `zip`, o
`map` e o `filter` guardam um `Iter[T]` e chamam o `next()` dele pelo
despacho por slot da fatia 6. Um programa que instancia um iterador só
para um tipo de item chama direto, porque o slot de uma classe só vira a
própria função. Uma cópia do prelude ganha a base que a classe declara,
como `class ListIter[T](Iter[T])`, com os argumentos que o checker dá à
base, e o fork passa a dar o tipo da base em `ClassInfo`. O item 32 pode
trocar a cadeia pelo `br_table` sem mudar o prelude.

Os tipos do typeshed viram classes do prelude:

| tipo do checker | classe do prelude |
|---|---|
| `Iterator[T]`, que o `reversed` de lista, tupla, `range` e `dict` dá, e `reversed[T]`, que o de `str` dá | `Iter[T]` |
| `enumerate[T]` | `Enumerate[T]` |
| `zip[tuple[A, B]]`, de um a cinco argumentos | `Zip2[A, B]`, e as outras pelo número |
| `map[R]` | `Map[R]`, a base de `Map1[A, R]` e das outras pelo número |
| `filter[T]` | `Filter[T]` |
| `range` | `Range` |
| `dict_keys[K, V]`, `dict_values[K, V]` e `dict_items[K, V]` | `DictKeys[K, V]`, `DictValues[K, V]` e `DictItems[K, V]` |
| `frozenset[T]` | `FrozenSet[T]` |

O `map[R]` não diz o tipo dos argumentos, e por isso `Map[R]` é uma base.
O mesmo vale para o `filter` com uma função e com `None`. O `for` sobre
um objeto de uma classe que herda de `Iter[T]` chama o `next()`, e o
`for` sobre `Range`, uma view ou `FrozenSet` chama antes o `iter()`. O
`for` direto sobre um `str`, uma lista, uma tupla e uma chamada de
`range` não muda.

#### Os commits

1. `compiler: let a class of the prelude extend another one`, com o
   `Cargo.lock` do fork
2. `compiler: give the iterators of the prelude the base Iter[T]`, com o
   `for` sobre qualquer `Iter[T]`
3. `compiler: add enumerate as a class of the prelude`, com o iterador
   da lista, da tupla e do `str`
4. `compiler: add zip as classes of the prelude`
5. `compiler: add map as classes of the prelude`
6. `compiler: add filter as classes of the prelude`
7. `compiler: add reversed over the iterators of the prelude`
8. `compiler: add range as a value`
9. `compiler: add the views of a dict as values`
10. `compiler: add frozenset as a copy of Set`

#### O que a implementação mudou

O fork ganhou três commits. O `ClassInfo` dá o tipo da primeira base,
uma instância de um `Protocol` de classe, como `Iterator[int]`, tem o
tipo da classe com os argumentos, e o `range` cujo vazio o checker
conhece é uma instância de `range`.

O `for` sobre um `dict`, uma view ou um `set` passou a usar um iterador
por parte, `DictKeyIter`, `DictValueIter` e `DictItemIter`, que herdam
de uma base comum, e o mesmo vale para o `reversed`. O `map` e o
`filter` têm uma base que o tipo do checker nomeia, `Map[R]` e
`Filter[T]`, e uma classe por forma, `Map1` a `Map5`, `FilterBy`,
`FilterTrue` e `FilterNotNone`. A função guardada num campo é chamada
por uma variável local, porque `self.f(x)` é uma chamada de método.

O programa lê um campo de uma cópia quando o builtin tem uma
propriedade com o nome, como `start` de um `range`. Uma cópia com o
método `hash` tem `hash` quando cada argumento de tipo tem. Uma chamada
sobre um valor de uma família de cópias, como `other.set_object()`
depois de `isinstance(other, FrozenSet)`, toma os tipos de uma cópia
para valores de qualquer tipo quando o programa não fez nenhuma.

O `frozenset` guarda um `set` e não herda dele, porque o `isinstance`
de um valor uniforme testa as cópias exatas de `Set`, e o `frozenset`
não é um `set`. O item 25 compila os operadores e as comparações de uma
view de chaves ou de pares de um `dict` e os operadores entre um `set` e
um `frozenset`. O compilador recusa a comparação de um `KeysView` ou de
um `ItemsView` de outro mapping. No prelude, uma view, como numa lista
de views, se compara e se ordena como um `set`, e o programa para na
comparação de uma view de chaves com uma view de pares do mesmo
tamanho, porque o prelude não desfaz um par de um valor de qualquer
tipo.
(Mudou em 27/dez/2026: o prelude já desfaz esse par, e a comparação dá o
resultado do CPython.)

### O item 24

Um valor de `Iterable[T]`, de `Iterator[T]`, de `Sequence[T]` ou de
`Mapping[K, V]` tem a forma uniforme e guarda o próprio objeto, sem adaptadora. Uma
`list[int]` passada a um `Iterable[int | None]` continua uma
`list[int]`, e `isinstance(xs, list)` e `type(xs)` respondem como no
CPython. A adaptadora na fronteira daria `False` a `isinstance(xs,
list)`.

#### A chamada sobre um valor estrutural

O `for`, o `len`, o `[]`, o `in` e os métodos sobre um valor desses tipos
viram a chamada de uma função gerada, uma por tipo, por método e pelas
`Rep` dos argumentos e do resultado. A lowering declara a função no
primeiro uso e escreve o corpo no fim, no mesmo ponto fixo de
`declare_copy_methods`, quando conhece todas as classes e cópias que o
programa instancia. O corpo tem um braço por classe que satisfaz o tipo,
com o teste exato da classe, e o braço é a chamada que o compilador faria
sobre um valor da classe, com a conversão do resultado para a `Rep` da
função. O `int` vira `i31ref`, o `bool` vira um dos dois `$Bool`, o
`float` vira um `$Float` novo, e uma tupla de tamanho fixo vira uma tupla
nova com os itens convertidos. Quando as `Rep` coincidem, a conversão não
gera nada.

As classes que satisfazem cada tipo são as do typeshed:

| tipo | classes |
|---|---|
| `Iterable[T]` | as cópias de `List`, `Tuple`, `Dict`, `Set` e `FrozenSet`, `Range`, as views, os iteradores que herdam de `Iter[T]`, as tuplas de tamanho fixo e o `str` |
| `Iterator[T]` | os iteradores que herdam de `Iter[T]` |
| `Sequence[T]` | as cópias de `List` e de `Tuple`, `Range`, as tuplas de tamanho fixo e o `str` |
| `Mapping[K, V]` | as cópias de `Dict` |

Um braço só existe quando o item da classe alarga para o item do tipo,
como `int` para `int | None`. Uma classe cujo item não alarga não chega
ali, porque o checker recusa o programa, e o fim da cadeia é o
`unreachable`. Uma classe do aluno com `__iter__` ou com `__getitem__`
num desses tipos é recusada até o item 27, que traz o iterador do aluno.

O braço de uma tupla de tamanho fixo copia os itens convertidos para uma
cópia de `Tuple` e chama o método dela. O custo cresce com o tamanho da
tupla, que o texto do programa fixa.

O `in`, o `index` e o `count` recebem um `object` no typeshed, e o
CPython compara pelo `==`, onde `1.0 in [1]` dá `True`. Quando o
argumento cabe no item da classe, o braço o converte e chama o método.
Quando não cabe, como um `int | None` numa `list[int]`, o braço percorre
os itens como valores uniformes e compara cada um pelo `==` uniforme.

A fatia de um `Sequence[T]` devolve um objeto da classe do valor, uma
lista de uma lista e um `str` de um `str`, sem conversão. O `keys()`, o
`values()` e o `items()` de um `Mapping[K, V]` têm os tipos
`KeysView[K]`, `ValuesView[V]` e `ItemsView[K, V]`, que são estruturais
também e guardam a view da cópia de `Dict`.

O `isinstance` com um desses tipos fica para o nó `Implements` do item 32.

#### O iterador

Um `Iterator[T]` guarda o próprio iterador, como um `Iterable[T]` guarda
o próprio objeto, e `e is it` dá `True` como no CPython. As classes dele
são os iteradores que herdam de `Iter[S]`, em que `S` alarga para `T`. O
`in` sobre um `Iterator` é recusado, como sobre um `Iterable`, e o `len`
não existe.

A classe `IterAs[S, T]` do prelude, que herda de `Iter[T]` e converte o
item de cada `next()` pela intrínseca `widen`, fica só por dentro. O
`for` e os consumidores, como `enumerate`, `zip`, `map` e `filter`,
pedem o iterador pelo `Method::Iter`, cujo braço embrulha num `IterAs` o
iterador de um item de outra `Rep`. O construtor de um iterador do
prelude também o embrulha, como em `e: enumerate[int | None] =
enumerate([1, 2])`. Nos dois casos o `IterAs` fica dentro do `for` ou
num campo do iterador, e o programa nunca o vê. Por isso ele não é braço
das funções estruturais.

O `iter()` sobre um `Iterator` tem uma função própria, cujos braços são
só as cópias de `Iter`, e não a do `Iterable`, que tem um braço por
classe iterável do programa. Um passo do `for` faz o despacho do
`iter()` uma vez e depois chama o `next()` do `Iter[T]`, pelo slot da
fatia 6.

#### Fora do item

A atribuição de uma função a um `Callable` cujo resultado é mais largo,
como `f: Callable[[int], int | None] = dobro`, passa no checker e o
compilador a recusa com "a variable with values of two types". Ela pede
a adaptadora que converte o resultado, e fica com o item 43, das funções
como valores.

#### Os commits

1. `compiler: widen an Iter[S] to an Iter[T] by the class IterAs`
2. `compiler: accept Iterable from typing as a uniform value`, com o
   `for` e a função gerada por método
3. `compiler: add the methods of Sequence over a uniform value`
4. `compiler: add the methods of Mapping over a uniform value`, com as
   views de `KeysView`, `ValuesView` e `ItemsView`

#### O que a implementação mudou

O plano dizia que uma classe cujo item não alarga não chega ao braço,
porque o checker recusa o programa. O checker aceita uma tupla que pode
ser uma `NamedTuple` numa tupla de outros tipos, e uma função numa
função de outro tipo, e o compilador não converte esses itens. A função
gerada recusa o programa com "an iterable whose items do not convert"
quando uma classe que o programa faz pode chegar ali e não tem braço. A
recusa é cautelosa: basta o programa declarar uma `NamedTuple` com
campos que caibam.

Um valor de `Iterable` pode ser um objeto de qualquer classe, como um
valor de `object`, e o `==`, o `str` e a verdade dele têm um braço por
classe do programa. O `in`, o `index` e o `count` com um argumento que o
método da classe não aceita vão para o módulo `sequence` do prelude, que
compara o argumento com cada item e lança as mensagens de cada classe
do CPython. Um argumento `None` passa como valor uniforme, porque um
parâmetro não guarda um valor `None`.

As chaves de um `Mapping` têm o tipo do `Mapping`, porque o tipo é
invariante nelas, e o braço chama o método do `dict` sem converter a
chave. O `in` com uma chave de outro tipo vai para `contains_object` do
`Dict`, que procura a chave pelo `hash`, como o CPython. O `hash` de um
valor uniforme ganhou um braço que lança o `TypeError` do CPython para
um objeto sem `hash`. O `in` de um par de outros tipos numa view de
pares vai para `contains_pair`. O `get` com um default chama `get_or`
com o tipo do default. As views do `typing` não têm `reversed`, e o
compilador recusa a comparação de uma view de chaves ou de pares, como
no `dict`.

Ficam de fora o `in` sobre um `Iterable` que não é `Sequence`, que
precisaria de um braço para cada classe e consumiria um iterador, o
`isinstance` sobre um valor uniforme, que fica com o item 32, e o
`index` e o `count` com argumentos nomeados. O `sum`, o `sorted` e o
`list` de um valor uniforme ficam com os builtins do item 25.

#### O iterador sem adaptadora

A revisão do item 24, em 22/nov/2026, mudou o desenho do iterador, com
três revisores, um do código, um da semântica do CPython e um do custo
no V8.

O compilador pode recusar um programa, mas um programa que ele aceita
tem que dar o resultado do CPython. O primeiro desenho dava ao
`Iterator[T]` a forma de `Iter[T]` e embrulhava num `IterAs` o iterador
de um item de outra `Rep`, supondo que ninguém pergunta a identidade de
um iterador. A suposição é falsa. Um `IterAs` é um objeto novo, e o
programa o vê:

```python
it = enumerate('q')
e: Iterator[object] = it
print(e is it, e == it)        # CPython: True True; antes: False False
```

Duas conversões do mesmo iterador dão dois objetos, e um iterador
convertido num campo de tupla ou num item de lista também perde a
identidade. Mais tarde o `isinstance` do item 32 e o `type` do item 37
veriam a classe `IterAs`. Desembrulhar o `IterAs` em cada um desses
pontos espalharia um caso especial por todo o compilador.

O `Iterator[T]` passou a ser um tipo estrutural, o `Kind::Iterator`, e
a seção "O iterador" descreve o desenho que ficou.

O `is` só aceitava um objeto de uma classe, e passou a aceitar um valor
uniforme cujo tipo garante um objeto, como `Iterator`, `Mapping` e as
views, com o `ref.eq`. O checker já recusa o `is` sobre um `Iterable` e
um `Sequence`, que podem guardar um `int` ou um `str`.

A leitura de uma variável de `Iterator[T]` que o checker estreita para
a classe do iterador virou o `narrow` comum de um valor uniforme, porque
o objeto é de fato dessa classe. Isso resolveu o achado 4 da revisão.
As três regras que o commit c486e31 pôs para o `IterAs`, o `Narrow` sem
teste de `target()`, a leitura `converted` e o `converts` do iterador,
saíram. O `for` sobre uma variável que o checker estreita para uma
união de classes, como depois de um `if` que atribui `enumerate` num
ramo e `reversed` no outro, continua recusado, como com o `Iterable`.

O `iter()` e o `next()` explícitos ficam com o item 27, que ganhou três
requisitos. O `iter()` de um valor uniforme devolve o próprio objeto
quando ele já é um iterador, por um método próprio que não passa pelo
`IterAs`. O `next(e)` sobre um `Iterator[T]` chama o
`next()` da classe no braço e converte o item. O `next(e, d)` com um
default de outro tipo leva o tipo do default na função, como o `get`.

O custo foi medido no V8. Antes o `next` sobre um `Iter[T]` já fazia o
despacho pelo slot, uma cadeia de `ref.test` sobre os descendentes da
cópia, e um iterador convertido fazia duas cadeias, a do `IterAs` e a
do iterador de dentro. O desenho novo faz uma cadeia só. Até uns oito
braços ele empata ou ganha, com cerca de 2,3 ns por item contra 3,0 no
caso que converte. O teste de classe a partir de um valor uniforme
custa cerca de 0,8 ns por braço, contra 0,3 a partir de um ref tipado,
e com 47 braços, o caso de um `Iterator[object]` num programa grande,
dá 37 ns contra 16. A função própria do `iter()` sobre um `Iterator`
encurta a cadeia para as cópias de `Iter`. O `reversed` de uma lista,
de uma tupla, de um `range` e de um `dict` tem o tipo `Iterator[T]` no
typeshed, e por isso também é uniforme.

O revisor do custo propôs uma classe base vazia `IterBase`, de que
`Iter[T]` herdaria, para a função fazer um único `ref.cast` para ela
antes da cadeia, com 14 ns para 47 braços. Ela fica de fora, porque a
fatia 6 decidiu que nenhum `ref.test` nem `ref.cast` nomeia um tipo sem
`final`, e o `IterBase` tem filhas. O cast para ela vira a cadeia de
`br_on_cast` sobre os tipos exatos, que custa o mesmo que a cadeia que
ele encurtaria. O `Dispatch` do item 32 troca a cadeia longa pelo
`br_table` de custo constante, para todas as funções estruturais.

A alternativa de manter o `Iter[T]` direto quando nenhuma outra `Rep`
alarga para a de `T` ganharia só a diferença do teste a partir do ref
tipado, com duas formas para o mesmo tipo, e ficou descartada.

Os commits:

1. `compiler: take Iterator from typing as a structural type`
2. `compiler: accept is between uniform values that are objects`
3. `compiler: drop the rules of IterAs from the reads of variables`
4. `compiler: leave IterAs out of the arms of a structural function`
5. `compiler: give iter over an Iterator a function of its own`
6. `docs: record how the iterator of item 24 keeps its object`

### O item 24a

O usuário decidiu os pontos abertos em 22/nov/2026. Uma comparação de
ordem entre dois `bool`, como `b < c`, `max(b, c)` e `sorted([b, c])`,
continua, porque os dois lados têm o mesmo tipo. O `float(b)` continua,
como conversão explícita, ao lado de `int(b)`. O `x ** 2` com `x` de
`float` continua, porque o `__pow__` do `float` declara um expoente
`int` e devolve `float`. O `n ** x` e o `pow(n, x)` com `n` de `int` e
`x` de `float` saem, como `1.5 + 1`.

Uma variável de tipo não junta tipos sem relação. Ela aceita os tipos
dos argumentos só quando todos cabem no maior deles, e vira esse maior.
`par(A(), B())`, com `B` derivada de `A`, dá `A`, e `par(1, 1.5)`,
`par(1, "a")`, `par(1, None)`, `max(x, n)` e `max(1, "a")` são erros.
A literal sem contexto segue a mesma regra, então `[1, "a"]` e `[n, x]`
são erros, e `xs: list[int | str] = [1, "a"]` continua.

O `sum` tem duas sobrecargas no typeshed do fork, `sum(Iterable[int])
-> int` e `sum(Iterable[T], start: T) -> T`. O CPython começa a soma do
`int` 0, então `sum(xs)` de uma lista de `float` soma um `int` a um
`float`, e devolve o `int` 0 para a lista vazia. O aluno escreve
`sum(xs, 0.0)`, e a nota do engine sugere o `0.0`.

O fork faz o resto sob o `strict_numbers`. Os operadores binários, o
unário e a ordem deixam de ler um `bool` como `int`, e o `bool` literal
perde o caminho próprio de `True + 1`. O `&`, o `|` e o `^` do `bool`
aceitam só outro `bool`. O `bool` não herda os membros do `int`, salvo
`__bool__`, `__int__`, `__float__`, `__hash__`, a igualdade, a ordem e
os de texto, então ele deixa de satisfazer `SupportsIndex` e
`SupportsAbs`. O `float` de um parâmetro de stub deixa de aceitar `int`,
e `SupportsFloat | SupportsIndex` num parâmetro de stub vale `float`,
como no `math.sqrt`. O compilador perde o `BoolAsInt` e o `IntAsFloat`
desses lugares, e os dois ficam só nas conversões explícitas.

### O item 32

O passo 4 do [plano do modelo de objeto](010-object-model.md) já
tinha posto o `Stmt::Switch` na IR e a cadeia de `ref.test` em
`emit/dispatch.rs`. O item fechou com a sondagem S3 e o id de classe.

A S3, de 27/nov/2026, no deno 2.9.6 com o V8 15.0 e sem o `wasm-opt`,
pôs N classes `final` sob uma raiz com o id e mediu um `Switch`, um
`isinstance` e um `Implements` sobre um valor uniforme, que paga um
`ref.cast` para a raiz. Os padrões são o rodízio das classes, o sorteio
por um gerador congruencial e o caso em que todo objeto é da última
classe da cadeia. O tempo é em nanossegundos por operação, o melhor de 5,
com 10^7 operações, cadeia contra id.

| N | `Switch`, rodízio | `Switch`, sorteio | `Switch`, última | `isinstance`, sorteio | `isinstance`, última |
|---:|---:|---:|---:|---:|---:|
| 2 | 2,4 / 2,8 | 9,2 / 9,0 | 2,9 / 2,8 | 8,6 / 8,7 | 1,7 / 2,8 |
| 4 | 3,4 / 4,0 | 13,3 / 13,4 | 4,4 / 3,4 | 10,2 / 8,7 | 2,5 / 2,8 |
| 8 | 5,4 / 4,3 | 16,8 / 16,9 | 9,5 / 3,0 | 11,2 / 8,7 | 4,1 / 2,8 |
| 16 | 9,3 / 4,2 | 21,1 / 18,3 | 15,5 / 3,0 | 13,9 / 8,7 | 8,1 / 2,8 |
| 32 | 17,0 / 4,2 | 27,8 / 18,7 | 31,7 / 3,0 | 19,2 / 8,8 | 14,0 / 2,8 |
| 64 | 35,4 / 4,5 | 50,8 / 20,0 | 73,3 / 3,3 | 27,9 / 8,9 | 26,3 / 2,8 |
| 128 | 79,3 / 5,7 | 91,9 / 25,4 | 163,8 / 3,9 | 48,0 / 9,2 | 51,4 / 2,8 |

No `isinstance`, a classe testada tem N/2 descendentes. O `Implements`
com N/2 classes que implementam dá os mesmos números pela cadeia, e uma
tabela de bits pelo id custa cerca de 2,8 ns com qualquer N. Até 4
braços a cadeia empata ou ganha por até 1 ns, o custo do cast para a
raiz, e de 8 em diante o id ganha sempre, por 3 vezes com 8 braços e por
40 vezes com 128 no caso da última classe.

O usuário decidiu por um mecanismo só, o id, em todo ponto e em todo
programa. Todo objeto leva os 4 bytes do id. O `Switch`, o `IsExact`, o
teste de classe e as funções uniformes do `repr`, do `str`, do `==` e da
comparação leem o id, e o cast para o struct de uma classe com
subclasses é um `ref.cast` só, no lugar da cadeia de `br_on_cast`. A
regra da fatia 6, de nenhum teste nomear um tipo sem `final`, dá lugar a
esta. O `Implements` entra com o primeiro uso, e o objeto `Type` da classe
entra no item 37, no lugar do `ClassOf` e do `$Class`. Os commits são:

1. `compiler: give each object the id of its class in a root struct`
2. `compiler: dispatch and test the class of an object by its id`
3. `compiler: dispatch the uniform functions of the emitter by the class id`

### O item 36

O item começou em 30/nov/2026. O usuário decidiu que a classe de um Enum
vira um valor geral já neste item, e não só nas posições de `for`, `len`,
`in`, chamada e `[]`. O `$Class` do item 37 pode reaproveitar o objeto.

#### O que já entrou

A classe de um Enum é um objeto de `EnumType`, uma classe do prelude em
`enum.py` com uma cópia só, em que `M` é uniforme. A primeira leitura de
`Cor` monta o objeto numa função gerada e o guarda num global, e cada
leitura seguinte dá o mesmo objeto. O objeto guarda os membros na ordem
da classe, os valores, e um `dict` por nome e outro por valor. Um
atributo que não é membro e um método da classe como valor ficam
recusados, porque são de `type`. O `cls` de um `classmethod` de um Enum
continua recusado como valor, e entra com o item 37.

Um método do prelude ganha o quadro de uma função do `enum.py` quando
`FRAMES`, em `cpython/enums.rs`, o lista. Todo `site()` dentro dele dá a
linha que a tabela diz. Assim `Cor["Z"]` mostra o quadro de
`__getitem__`, e `Cor(5)` os de `__call__` e de `__new__`. `Cor(v)` aceita
`v` de `int`, `float`, `bool`, `str` ou `None`, ou um membro da classe,
que o `dict` acha como o CPython acha, e recusa os outros tipos.

Um apelido é outro nome de um membro, guardado em `Member::aliases`. O
`@unique` de uma classe com apelido lança o `ValueError` do CPython no
comando `class`, com o quadro do decorador e o de `unique` no `enum.py`.

O fork do `ty` dá ao `auto()` a contagem dos `auto()` da classe mais 1, e
o CPython dá o maior valor anterior mais 1. Em `A = 1` seguido de
`D = auto()`, o checker vê `D` como apelido de `A`. O compilador recusa a
classe, porque os membros não batem com os do checker, e a correção no
fork espera a decisão do usuário.

#### O `IntEnum`

O usuário decidiu que um membro de `IntEnum` é um `int` em todo lugar,
como no CPython. Ele vai para uma variável `int`, para uma `list[int]`,
para um parâmetro `int` de uma função do aluno e para um `dict` de chaves
`int`, e guarda a identidade e o `repr`, de modo que `print([N.A])`
escreve `[<N.A: 1>]` e `isinstance(x, int)` dá `True`.

O membro continua um objeto da sua classe. Toda classe de `IntEnum`
descende de `IntMember`, uma classe do prelude com os campos `name: str` e
`value: int`, que são um prefixo dos campos de todo membro. O
`enum_members` aceita a ordem de bases do `IntEnum`. Como `IntMember` tem
subclasses, a sua struct não é final, e o teste de que um valor uniforme
é um membro de `IntEnum` é um `ref.test` nela.

Para a descida, um valor do tipo `N` é um `int`. O `rep_of` de
`Instance(N)` e de `EnumMember(N, _)` dá o uniforme, e assim as cópias do
prelude, que se distinguem pela representação, tratam `list[N]` como
`list[int]`. Os testes de forma tratam `N` como `Shape::Int`, também
dentro de uma união. Esses testes são `is_number_shape`, `is_int_only`,
`members` e `member_reps`, `number_reps`, `item_shape`, o
desempacotamento, `is_str_shape` e `set::plain`. Um embrulho em volta de `expr_shape` não
bastaria, porque a forma vem também de `declared_shape`, `slot_shape`,
`named_shape`, `function_info`, `class_info` e `call_target`.

Alguns pontos leem a forma crua:

- a leitura de `.name`, de `.value` e dos métodos de `N`, que vem antes de
  `number_property` e estreita o uniforme para o objeto de `N`;
- `x is N.A`, que dá `ref.eq` quando um dos lados é um membro de `IntEnum`
  ou de `StrEnum`, porque cada membro é um objeto único;
- `isinstance(x, N)`, o `match` e o teste de classe;
- `enum_call`, que mantém o uniforme em vez de estreitar para o objeto, e
  `class_value_attribute`, que alarga o membro, sem o que `-N.A` iria
  para o `special_neg` de um objeto;
- os testes do próprio Enum, como `finds_member` e `enum_members`.

A leitura de `self` num método de `N` alarga o objeto para o uniforme.
`+N.A` estreita para `int` e encaixota de novo, porque o CPython dá `1`.
`sum(xs, N.A)` fica recusado, porque o CPython devolve o próprio membro
para uma lista vazia. As funções do prelude que devolvem `int`, como
`int()`, `abs`, `round` e `range`, já dão um `int` novo, como o CPython.

No emissor, cada caminho do uniforme que hoje reconhece o `int` pelo
`i31` e o `bool` pelo `$Bool` ganha o caso do `IntMember`, que lê o
campo `value`:

- `unbox_int`, que hoje dá 0 para um objeto;
- `is_instance` com `int`, e o `has` de `Expr::Expect`;
- a verdade do uniforme, que hoje dá `True` a todo objeto;
- a igualdade e a ordem do uniforme, que hoje comparam um objeto pela
  identidade, e o `uniform_as_f64`.

O `classes_in` acha as classes pela representação, e o uniforme não
mostra `N`. Por isso a declaração de uma classe de `IntEnum` declara
junto as funções de `str` e de `repr` da classe, e o despacho do uniforme
as acha. O `repr` do membro é `<N.A: 1>`. O `exact_str` e o
`exact_format` ganham um ramo de `IntEnum` que usa o `str` e o
`format_int` do `value`, de modo que `format(N.A, "5")` dá `'    1'`. O
`hash_source` olha a base `IntMember` antes do nome, e o `hash` é o do
`int`. O `type_name_body` testa `IntMember` antes de `primitive_tests`, e
`type(N.A).__name__` dá `'N'`.

O prelude classifica um valor pelo `isinstance`, pelo `kind_of` e pelo
`as_int`, que passam pelos mesmos testes do emissor, e assim `number.py`,
`percent.py` e `range.py` tratam o membro como `int` sem mudança. `N(v)`
acha o membro pelo `dict` de valores, cujo `hash` e cuja igualdade são os
do `int`, e dá `N(True)`, `N(1.0)` e `N(M.A)` como o CPython.

O compilador recusa num `IntEnum` um valor `str`, que o CPython converte
para `int`, e um `__str__`, `__repr__` ou `__format__` da classe, porque
`N` não aparece no `classes_in` e as perguntas sobre que métodos do
programa uma chamada pode alcançar dariam a resposta errada.

#### O `StrEnum`

Um `str` é `Rep::Str`, uma referência a um `$Str`, que é um
`(array (mut i32))`. Um array não tem subtipo com campos a mais, e assim
o membro de `StrEnum` não pode ser um `$Str` com o nome junto. A
identidade do membro passa a ser um array próprio, com o texto do valor
e distinto de todo outro, e o campo `value` guarda outro array, o `str`
comum que `S.P.value` dá. O array do membro vem de um caminho novo, e
não do `literal_global`, que um literal `"p"` do programa divide. Um
valor do tipo `S` é `Rep::Str`, e os testes de forma tratam `S` como
`Shape::Str`, como tratam `N` como `Shape::Int`.

Só alguns pontos procuram o membro de um `str`. Uma função do emissor
procura o array entre os membros de `StrEnum` do programa, pela
identidade, e dá o membro ou nulo. Um programa sem `StrEnum` não paga
nada. Os pontos são:

- `repr_of`, em `str.py`, que todo `repr` de um `str` usa e que dá
  `<S.P: 'p'>` para um membro, também na mensagem de `int(S.P)`, de
  `float(S.P)` e do `KeyError`;
- `type(x)` e `isinstance(x, S)`;
- `.name`, `.value` e os métodos de `S`, que procuram só entre os membros
  de `S`;
- `x is S.P`, com o `ref.eq` do `IntEnum`.

O CPython devolve um `str` exato em `str(s)` e nas operações que não
mudam o texto, e o compilador devolveria o array do membro, cujo `repr`
seria o do membro. A concatenação, a repetição, a fatia e o índice do
emissor já copiam, e também o `Expr::Join`, o `join`, os `split`, os
`strip`, a troca de caixa e o `expandtabs` de `str.py`. Copiam sempre,
sem testar se o array é de um membro, os ramos que hoje devolvem o
argumento:

- o `str_of` de um `Rep::Str`, que serve a `str(s)` e a `f"{s}"`;
- o ramo de `Rep::Str` do `add_str_uniform`;
- `str_or_none`, em `str.py`;
- o `format_str` com especificação vazia;
- `replace` sem ocorrência, `removeprefix` e `removesuffix` sem o afixo,
  o `zfill` sem preenchimento e o `pad` de `center`, `ljust` e `rjust`.

Como o `is` entre `str` fica recusado, a cópia não muda nada que um
programa possa ver num `str` comum. O `format` com especificação não
vazia que não muda o texto, como `format(s, "1")`, e o `partition` sem o
separador devolvem o próprio membro no CPython, e o código de hoje já
faz o mesmo.

O compilador recusa num `StrEnum` um valor que não é `str`, que no
CPython lança `TypeError`, e um `__str__`, `__repr__` ou `__format__` da
classe, que um `Rep::Str` não teria como chamar. O `auto()` de um
`StrEnum` dá o nome em minúsculas no `ty`, e o ramo do `auto()` do
compilador passa a dar o mesmo.

#### O `Flag` e o `IntFlag`

O `Flag` e o `IntFlag` seguem o `enum.py` no prelude em Python. Uma
combinação que não é membro, como `P.R | P.W`, é um pseudo-membro que o
primeiro uso cria e que um `dict` por valor guarda, de modo que duas
combinações iguais são o mesmo objeto. O `repr` é `<P.R|W: 6>`, e a
iteração dá os membros de uma combinação. O `name` é `str | None`,
porque `P(0).name` dá `None`.

O `Flag` é estrito, e `P(8)` lança o `ValueError` de `_missing_` com os
quadros do `enum.py`. O `IntFlag` guarda os bits que não são membros, e
`Q(8)` dá `<Q: 8>` e `Q.R | 8` dá `<Q.R|8: 12>`.

O usuário decidiu que o `IntFlag` segue o CPython também quando passa
por um `int`. Os operadores `|`, `&`, `^` e `~`, e as formas com
atribuição, despacham ao rodar, e `def f(x: int): return ~x` com um
membro dá `<Q.W|X: 3>`. Cada um desses operadores sobre um uniforme
testa se um operando é um `IntFlag` e chama o operador do `enum.py`. Só
um programa com `IntFlag` emite o teste. O resto do `IntFlag` é o do
`IntEnum`.

O `auto()` de um `Flag` dá as potências de 2. O usuário decidiu corrigir
o fork do `ty`, que dava a contagem mais 1 e dava ao `Self` de um método
de um pseudo-membro o tipo do membro. Os dois commits do fork estão em
`spython-0.5`.

O compilador recusa um membro negativo num `Flag`, um bit que só um
membro de vários bits tem, e um operador entre flags de duas classes.
Entre `IntFlag`s de duas classes que passam por um `int`, o programa
para ao rodar.

#### O resto do item

Um membro com valor de tupla e `__init__`, como `TERRA = (5.97e24,
6.37e6)`, tem os campos que o `__init__` atribui, e o `value` é a tupla.
O valor de tupla é um literal que o emissor monta num global. O
`__init__` só entra num `Enum` simples, e roda para cada membro no
comando `class`, com os quadros do `enum.py`. Os campos vêm dos
atributos que o `__init__` atribui, e o compilador recusa um apelido
numa classe com `__init__`, um `__init__` que pode deixar um campo sem
valor e os nomes `name` e `value`.

O `TypedDict` é, ao rodar, um `dict` com chaves `str` e valores na forma
uniforme. O usuário decidiu que o fork do `ty` dá ao `TypedDict` a forma
`dict[str, object]`, e a leitura de uma chave estreita para o tipo que o
`ty` dá a ela. O comando `class` dá um global de tipo, como o `NewType`,
e a chamada da classe faz um `dict` como a chamada de `dict`. A classe
como valor fica recusada até o item 37.

#### Os commits

1. `compiler: treat IntEnum and StrEnum as int and str in rep_of`
2. `compiler: read the value of an IntMember in the uniform paths`
3. `compiler: take IntEnum with members that are ints of the uniform`
4. `compiler: copy a str where an operation returns its argument`
5. `compiler: take StrEnum with members that keep an array of their own`
6. `compiler: take Flag and IntFlag with the pseudo-members of enum.py`
7. `compiler: dispatch the bit operators of a uniform to IntFlag`
8. `compiler: take a member of an Enum with a tuple and __init__`
9. `compiler: take TypedDict as a dict with keys of str`

O commit 8 virou dois, um para o valor de tupla e outro para o
`__init__`. O 6 veio depois do commit do lock que traz o fork corrigido
para o `Flag`, e o 9 depois do commit do lock que traz a forma do
`TypedDict`.

O commit 2 vem antes do 3, porque a descida sozinha emitiria membros que
o `unbox_int` lê como 0. Cada commit tira das sondas as que passam a dar
a saída do CPython.

### O item 37

O item começou em 1/dez/2026. Hoje o compilador recusa toda classe como
valor, exceto a de um Enum, e recusa `type(x)` e `issubclass`. O
`type(x).__name__` só existe por dentro, na função `type_name` de
`lower/prelude.rs`, que as mensagens de erro e o prelude usam. As sondas
`issubclass`, `empty_class`, `type_builtin` e `o_type_param_value`
esperam este item. A seção passou por três revisões, uma técnica, uma de
escopo e uma de risco, com o CPython 3.13 como oráculo.

#### O checker

O fork do `ty` só dá forma a uma classe literal. `type[A]` de uma classe
que não é final, `type(x)` de um parâmetro, `x.__class__` e `type[Self]`
viram `Shape::Other`, e `call_target`, `attribute_owner` e
`call_bindings` só conhecem a classe literal. Um commit no fork dá a
`type[C]` uma forma própria, distinta de `Shape::Class`, que é a classe
exata, e ensina essas três funções a tratar `type[C]` e `type[Self]`. O
`type[Cor]` de um Enum já funciona, porque o `ty` dobra o `type` de uma
classe final na classe literal.

#### O objeto da classe

O objeto de uma classe é um objeto de `Type`, uma classe nova do prelude
em `type.py`, cujo `type_name` dá `type`. Ele guarda o `__name__`, o
`__qualname__`, o `__module__`, o id da classe e o id da última classe
que descende dela, que o item 32 numerou em pré-ordem. O `__module__` é
o do arquivo da classe, `__main__` para o programa. O `__repr__` escreve
`<class '__main__.A'>`, e `<class 'int'>` quando o módulo é `builtins`.
O `==` é o da identidade, que o objeto herda.

O objeto de uma classe do programa é um global imutável, montado como
os membros de um Enum, pelo `ir::Class::members` e pelo
`object_literal` do emissor. Um literal novo, `Literal::ClassId`, dá o id
da classe ou o da última descendente, que só o emissor conhece. Assim a
leitura do nome da classe é um `global.get`, sem função nem teste, e
`type(x) is C` é um `ref.eq`. Este objeto toma o lugar do `$Class` da
seção Classes, e o `ClassOf` da IR não entra.

O `EnumType` do item 36 passa a descender de `Type`, e cada Enum
continua com o objeto que o `enum_value` monta na primeira leitura,
porque ele guarda listas e `dict`s. O `EnumType` ganha um `type_name`
próprio, que dá `EnumType`, e o módulo `enum`. Hoje ele não tem
`type_name`, e a mensagem de `f"{Cor:>10}"` diz `enumtype.__format__`,
onde o CPython diz `EnumType.__format__`. Um valor que pode ser a
classe de dois Enums diferentes, ou de um Enum e de outra classe,
alarga para `Type`.

O CPython tem uma classe para muitas classes do prelude, e duas para
uma. As cópias de `List[T]` são `list`, os `Zip1` a `Zip5` são `zip`, os
`Map1` a `Map5` são `map`, `FilterBy` e `FilterTrue` são `filter`,
`RangeIter` e `RangeRevIter` são `range_iterator`, os `reversed` de tupla
e de `str` são `reversed`, e toda tupla de forma fixa é `tuple`. Já o
`StrIter` dá `str_ascii_iterator` ou `str_iterator`, conforme o texto. Por
isso o objeto de um builtin vem de uma tabela do prelude, um `Dict[str,
Type]` pelo nome que o `type_name` dá ao rodar. A primeira consulta de
um nome monta o objeto com um id negativo novo, distinto dos outros.
`int`, `float`, `bool`, `str`, `NoneType`, `function`, `object` e `type`
passam pela mesma tabela. `type(Type)` e `type(type)` dão o objeto de
`type`, e `type(Cor)` dá o de `EnumType`.

O `hash` de um objeto de classe é o id, que só o `dict` e o `set` usam.
`hash(A)` e `id(A)` ficam recusados até o item 38, porque o CPython
escreve um número que muda a cada execução, em decimal, e o marcador dos
testes só troca o `0x`. O item 38 decide se o `id(A)` dele segue o
mesmo número. A ordem de um `set` de classes entra nas divergências
declaradas, como a seção Classes já diz.

O nome de um `TypedDict` é hoje um global `Rep::Bool` em `type_forms`, e
passa a guardar um objeto de `Type` com um id negativo, para o `print`,
o `is` e o `__name__`. `type(T)` de um `TypedDict` fica recusado, porque
o CPython dá `typing._TypedDictMeta`.

Na implementação, o `TypedDict` ganhou a subclasse `TypedDictType` de
`Type`, cujo `type_name` dá `_TypedDictMeta`, e a tabela dos builtins dá
a ela o módulo `typing`. Assim `type(T)` dá a saída do CPython, também
quando `T` passa por um valor `object`, onde a recusa não alcançava. O
objeto tem um intervalo de ids vazio, e o `isinstance` e o `issubclass`
com ele continuam recusados.

#### `type(x)`

`type(x)` e `x.__class__` são uma função tardia, como o `type_name` de
hoje, com um braço para cada classe que `classes_of` acha, só entre as
instanciadas, mais os testes dos primitivos no uniforme. O braço de uma
classe do programa lê o global da classe, e o de uma classe do prelude
consulta a tabela pelo `type_name`.

O `type_name` de hoje erra o membro de `StrEnum`, porque devolve `str`
para todo `Rep::Str` antes de testar o membro, e `"%d" % s` com
`s: str = S.P` diz `not str`, onde o CPython diz `not S`. Um commit
próprio corrige isso antes do item, e o `type(x)` usa os mesmos testes.
O membro de `IntEnum` já saía certo, porque o `int` do programa é
uniforme e guarda o objeto do membro. O
`type_name` continua com os textos constantes, e não lê o objeto da
classe, porque as mensagens de erro do prelude o chamam sobre o
uniforme, e cada programa que usa um `dict` ganharia o objeto de toda
classe.

O nome de um builtin como valor, como `type(x) is int` e `print(int)`,
dá o objeto da tabela, fora da posição de um `Callable`, que fica para o
item 43. O `type` de uma função é `function` para toda `Rep::Func`, e o
item 43 revê a tabela quando o método ligado e o builtin virarem
valores, porque o CPython dá `method` e `builtin_function_or_method`.

#### A chamada e os atributos

A chamada de um valor de classe, como `c(v)`, `type(self)(v)` e
`lexers[nome](**opts)`, roda o valor, depois os argumentos em
temporários, e despacha pelo id que o campo do objeto guarda. O
`Stmt::Switch` ganha a forma em que o valor é um `int` com o id, que o
emissor passa direto ao `by_id`, sem ler o cabeçalho de um objeto. Cada
braço é a chamada direta da classe do braço, com a ligação dos
argumentos ao `__init__` dela, de modo que os defaults, os nomes e as
conversões são os da subclasse, como no CPython. Um braço cuja ligação
falha lança o `TypeError` do CPython, como `B.__init__() missing 1
required positional argument: 'y'`. A seção Classes previa uma
adaptadora por subclasse, e o braço faz o mesmo papel sem a função a
mais.

Os braços são as classes que descendem da classe do tipo estático, ou
de cada classe de uma união, e que são instanciadas, nomeadas como
valor ou o `cls` de uma cópia de `classmethod`. A lista é tardia, e o
`late_state` passa a contar as classes com objeto, de modo que uma
classe que ganha objeto numa rodada refaz as chamadas das rodadas
anteriores. A função que lê essa lista liga o `reads_classes`, como o
`descendants` e o `classes_in` fazem.

O mesmo despacho serve à leitura de um atributo de classe, de um
`ClassVar`, inclusive um `ClassVar[type[A]]` que a subclasse redefine,
e à chamada de um `classmethod` e de um `staticmethod` por um valor de
classe. `c.m(x)` com um método de instância fica recusado, porque o
CPython chama o `m` da classe de `c` e não o da classe de `x`.

O `cls(...)` dentro de uma cópia de `classmethod` continua uma chamada
direta, porque o item 34 já faz uma cópia por classe, e nunca passa pelo
despacho. O `cls` como valor é o global da classe da cópia.

Na implementação, os braços são todas as classes do programa que
descendem da classe estática, sem a lista tardia. Toda classe já está
declarada antes do corpo do módulo, e um valor de `type[A]` só guarda
`A` ou uma descendente, de modo que a lista completa é correta e mais
simples. Um braço de uma classe que o programa nunca usa custa só o seu
código. Cada braço liga os argumentos guardados em temporários por
`held_args`, que faz o `arguments` ler os temporários e o
`bindings_by_name` ligar pela posição e pelo nome, como o CPython, e não
pelos nomes que o checker ligou ao `__init__` da classe estática.

#### `isinstance` e `issubclass`

`isinstance(x, c)` e `issubclass(b, a)` com um valor de classe do
programa testam o intervalo de ids, em Python no prelude. Um intrínseco
novo dá o id da classe de um valor. Ele dá a classe de um membro de
`IntEnum` e, pela busca do item 36, a de um membro de `StrEnum`, e um id
que nenhum intervalo contém para um primitivo. `issubclass` com dois
nomes de classe se resolve na compilação, como o `isinstance` com um
nome, e `issubclass(c, object)` dá `True`.

`isinstance(x, type)` dá `False` quando `x` é um objeto do programa,
porque nenhuma classe do programa descende de `type`. O pygments testa
`isinstance(lexer, type) and issubclass(lexer, RegexLexer)` com `lexer`
de tipo `Lexer`, e o `issubclass` vira código morto.

O intervalo vale só com herança simples. Ficam recusados o
`isinstance` e o `issubclass` com um valor de classe de um builtin, com
um `TypedDict`, que no CPython lança `TypeError`, e com um builtin como
segundo argumento, como `issubclass(c, int)`, exceto `object`.

#### Fora do item

- `type[T]` com `T` variável de tipo, no item 39 e no passo 5 do modelo
  de objeto.
- O `__qualname__` de uma classe local ou aninhada, no item 40.
- Um builtin como `Callable`, como `map(int, xs)`, e a chamada de um
  builtin por um valor de classe, como `t = type(x)` e `t("3")`, no
  item 43.
- O `**options` da chamada por um valor de classe, que o pygments usa em
  toda chamada desse tipo, no item 44.
- As classes de exceção e a chamada de um valor `type[E]` de exceção,
  como `raise self.exception(value)` no pygments, nos itens 46 e 47.
- O `__module__` com o nome pontuado de um módulo importado, que o
  `{cls!r}` do pygments escreve, no item 51.
- A chamada de um valor de uma classe abstrata, no item 41, que lança o
  `TypeError` do CPython ou a recusa.
- `hash` e `id` de um valor de classe, no item 38.
- A chamada de um `NamedTuple` e de um `TypedDict` por um valor de
  classe, `type()` de um `TypedDict`, `__bases__`, `__mro__` e
  `__subclasses__()`, na tabela "O que fica de fora".

#### Os testes

Os testes ficam em `compiler/tests/run/classes.rs` e, os de `isinstance`
e `issubclass`, em `compiler/tests/run/isinstance.rs`, com o CPython como
oráculo. Eles cobrem:

- uma base e duas subclasses em `type(x)`, `type(x) is C`,
  `type(self) == type(other)` e `print(type(x))`;
- um Enum, um `IntEnum` e um `StrEnum` em `type(x)`, `type(Cor)`,
  `Cor < A` e `f"{Cor:>10}"`;
- um uniforme com cada primitivo, e `type(zip([1])) is type(zip([1],
  [2]))`, `type(iter("a")) is type(iter("é"))` e os outros pares da
  tabela;
- `type(self)()` num método herdado por uma subclasse que nunca é
  nomeada, e `cls()` num `classmethod` chamado só pela subclasse;
- a chamada por valor com o default da subclasse, com outro nome de
  parâmetro e com o `TypeError` de um braço, e a ordem `g()(h())`;
- `type[A] | None`, `type[A] | B` estreitado pelo `isinstance`, um
  `ClassVar[type[A]]` lido por `self`, um `dict` com chave `cls` dentro
  de um `classmethod` e um `staticmethod` chamado por um valor de classe;
- a lista e o `dict` de classes, e `isinstance(x, type)`.

#### Os commits

1. `compiler: give a StrEnum or IntEnum member its class in type_name`
2. `compiler: give EnumType its own name in type_name`
3. No fork do `ty`, `give type[C] a shape of its own`, e aqui
   `all: take the ruff fork commit that shapes type[C]`.
4. `compiler: add a prelude class Type for the value of a class`
5. `compiler: give each builtin type an object of Type by its name`
6. `compiler: lower type(x) and x.__class__ to the class object`
7. `compiler: switch on the id of a class held in an int`
8. `compiler: call a class value and read its attributes by its id`
9. `compiler: raise the TypeError of __init__ in a class value call`
10. `compiler: take isinstance and issubclass with a class value`
11. `compiler: give a TypedDict class an object of Type as its value`

Os commits 1 e 2 corrigem erros de hoje. Cada commit tira das sondas as
que passam a dar a saída do CPython.

O commit 1 virou `compiler: give a StrEnum member its class in
type_name`, porque o `IntEnum` já estava certo. Antes do 6 entrou
`compiler: make EnumType a subclass of Type`, com o `Expr::ClassId`, que
o `type(x)` de um valor que pode ser membro de um Enum pedia. O 8 virou
dois, `compiler: call a class value through the id of its object` e
`compiler: read the attributes of a class value through its id`, e
depois dele entrou `compiler: read cls in a copy of a classmethod as its
class value`. O 10 trata também o `issubclass(x, A)` de um objeto do
programa, que o pygments escreve depois de `isinstance(x, type)` e que
lança o `TypeError` do CPython. Por fim, `compiler: call a class value
that an attribute holds` leva `self.kind(3)`, com `kind` um
`ClassVar[type[A]]`, à chamada por valor de classe.

Dos testes da lista acima, o `dict` e o `set` de classes esperam o item
38, porque o compilador ainda não tem chave de objeto, e o `hash(A)` e o
`id(A)` ficam recusados até lá. A lista de classes, o `isinstance(x,
type)` e os outros casos estão em `classes.rs`, `isinstance.rs`,
`enums.rs` e `dict.rs`.

### O item 38

O item começou em 1/dez/2026. Hoje o compilador recusa uma classe com
`__call__`, `__abs__`, `__int__`, `__float__`, `__pos__`, `__invert__`,
`__index__`, `__round__`, `__delitem__`, `__reversed__`, `__lshift__`,
`__rshift__` ou `__matmul__`, porque a lista `COMPILED_SPECIAL` de
`lower/class.rs` não os tem. Recusa também o nome `NotImplemented`, o
`id`, o `hash` de um objeto sem `__eq__`, e assim o `set` e a chave de
`dict` desse objeto, e escreve `<__main__.P object>` e `<enumerate
object>` sem o endereço. As sondas `abs_special`, `dunder_call`,
`dunder_hash_identity`, `reversed_special`, `int_special`, `matmul`,
`not_implemented`, `not_implemented_ann`, `id_print` e
`print_obj_default_repr` esperam este item. A seção passou por três
revisões, uma técnica, uma de escopo e uma de risco, com o CPython 3.13
como oráculo.

As outras sondas da parte 7f têm outro destino. A `delitem` apaga um
item de lista dentro do `__delitem__`, e espera o `del` da parte 7h. A
`bound_method_value` e a `print_func` vão para a parte 7g, com o item
43. A `ellipsis_stmt` e a `class_docstring_ellipsis` são do item 41. A
`o_super_args` e a `enum_mixed` vão para a tabela "O que fica de fora",
a primeira porque `super(C, self)` já está nela, a segunda porque um
Enum com valores de tipos diferentes pede um valor uniforme em cada
membro, sem uso para o aluno.

A definição do item fala do `hash` e do `id` de uma classe sem `__eq__`.
O `id` vale para todo objeto com referência, como no CPython, e só o
`hash` depende do `__eq__`.

#### A identidade

Um objeto ganha a identidade, um número `n` a partir de 1, na primeira
vez que o programa a pede. Um campo `i32` mutável guarda o número, com
0 antes do primeiro uso, e um global conta os números já dados. Criar
o objeto grava só o 0. O `id(x)` dá `16 * n`, o `hash(x)` dá `n` e o
`repr` padrão escreve `0x` seguido de `16 * n` em hexadecimal, calculado
em `i64`. Assim `hex(id(x))` dá o número do `print(x)`, e `hash(x) ==
id(x) >> 4` vale como no CPython do Linux, que alinha os objetos em 16
bytes e gira o endereço 4 bits no `hash`.

O número difere do CPython, que dá `0x7f...` e também muda a cada
execução. O `id` sai pequeno e segue a ordem do primeiro pedido, e um
`sorted(objs, key=id)` dá outra ordem. As duas coisas entram nas
divergências declaradas. Os testes trocam ` at 0x[0-9a-f]+>` por um
marcador nas duas saídas, e só essa forma, para que um `hex(255)`
errado continue visível. A troca vale para os testes de `run/` e para
as sondas, que passam por `run_at`.

O `id` e o `hash` dão um `int` de 31 bits, e o programa para, como em
outro `int` grande, quando `16 * n` ou `n` passam do limite. O contador
para o programa antes de dar a volta no `i32`, porque a volta daria o
mesmo número a dois objetos. O `repr` não para. A fatia 8 tira o limite
junto com o dos outros `int`.

O campo fica no emissor, como o id da classe, e não entra nos campos da
classe da IR, porque a lowering usa a posição absoluta dos campos, como
o `NAME` e o `VALUE` de um membro de Enum. Um nó novo da IR,
`Expr::Identity`, lê o número e o dá na primeira leitura. Quando a IR
pronta tem algum `Expr::Identity`, o `$Obj` ganha o campo logo depois
do id da classe, e todo objeto do programa o tem na mesma posição.
Assim ler a identidade de um valor uniforme é um `ref.cast` para `$Obj`
e um `struct.get`, sem teste, e nenhuma análise decide que classe leva o
campo. Um programa sem identidade não paga nada, e um programa com ela
paga 4 bytes por objeto. O `struct.new` de cada objeto grava o 0, no
`push_class_id`, no `empty_object`, no `object_literal` dos membros de
Enum e dos objetos de classe e no `sentinel`. O `class_struct` passa a
dar a mutabilidade por campo, porque o campo é mutável mesmo numa classe
imutável, como `Type` e os membros de Enum.

A seção Classes punha o campo só nas classes que pedem a identidade, por
uma análise da lowering. A revisão mostrou que a análise erra para
menos, porque um valor de `object` pode ser objeto de uma cópia que a
lowering faz depois, e por isso o campo passa a valer para o programa
inteiro.

O objeto de classe do item 37 é um objeto de `Type`, e o de um builtin
vem da tabela do prelude. Os dois recebem a identidade pelo mesmo campo.
Assim `hash(A)`, `id(A)`, `{int, A}`, `{A: 1}`, `{Cor}` e `hash(Cor)`
deixam de ser recusados. A regra do item 37 de que o `hash` de um objeto
de classe é o id dele sai, e o `hash` é o `n`, como em todo objeto.

O `id` fica recusado para um valor cujo tipo estático admite um valor
sem referência ou com identidade que o CPython compartilha. São eles o
`int`, o `float`, o `bool`, `None`, o `str`, a tupla de toda forma, o
`frozenset`, o `range`, `object` e as uniões que têm algum deles. O
CPython dá o mesmo objeto para duas tuplas constantes iguais e para a
tupla vazia, e o compilador não. O `id` vale para os objetos das classes
do programa, para a lista, o `dict` e o `set`, para os objetos de
classe e para os iteradores do prelude. O `id` e o `hash` de uma função
ficam recusados até o item 43.

#### O `repr` padrão

O `repr` de um objeto de uma classe do programa sem `__repr__` escreve
`<__main__.P object at 0x10>`, e o `str`, o `print`, o `f"{x!r}"` e o
`repr` de uma lista desses objetos vão pelo mesmo caminho. Hoje esse
`repr` é um texto pronto na compilação, `"<__main__.{name} object>"`, em
`lower/class.rs`, e o commit o troca pela chamada de uma intrínseca nova,
`default_repr(self)`, com o nome que o `type_name` dá. Uma classe local
escreve `<__main__.f.<locals>.P object at ...>`, e uma classe dentro de
outra `<__main__.O.In object at ...>`. Os iteradores do prelude têm o
`__repr__` em Python, que passa a chamar a mesma intrínseca. Assim
`print(enumerate(xs))` escreve `<enumerate object at 0x20>`, e o mesmo
vale para `map`, `filter`, `zip`, `reversed` e os iteradores de lista,
de `range`, de `dict` e de `set`.

#### O `hash` e a igualdade de identidade

O `hash_source` de `lower/hash.rs` já devolve `Source::Identity` para uma
classe sem `__eq__` e sem `__hash__`. O `class_hashable` a trata como sem
`hash`, e por isso recusa o `set` e a chave de `dict`. O `exact_hash` e
o `uniform_hash_body` a mandam ao `hash` de um valor uniforme, que chega
ao `unreachable` do emissor. O item faz o `class_hashable` aceitar
`Source::Identity` e dá o `n` nos três. O `hash` de identidade que nasce
dentro do prelude, como o `hash_of` de um `dict` de `object` ou o campo
uniforme de uma tupla, passa pelo `uniform_hash_body` e ganha o mesmo
caminho. O `==` desses objetos já é o da identidade, pelo `object_eq` do
prelude. A ordem de um `set` desses objetos difere da do CPython, como a
seção Classes já declara.

#### Os métodos de um operando

Cada método de um operando vira a chamada do método pelo caminho geral
de uma chamada de método, com a ligação dos argumentos aos parâmetros,
os defaults e o despacho pela classe exata do objeto.

- `x(args)` com `x` um objeto chama `__call__`, com os argumentos
  nomeados e os defaults. A chamada chega ao `call_value` de
  `lower/call.rs`, que hoje recusa um valor que não é função, e ganha
  um braço para o objeto. `self.f(1)`, com `f` um campo que guarda o
  objeto, passa pelo `method_call` e fica recusado. Um braço liga os
  argumentos pela assinatura da classe exata, e assim `a(x=1)` com um
  `__call__(self, y)` na subclasse dá o `TypeError` do CPython. Passar o
  objeto onde se espera um `Callable`, como em `map(A(), xs)` e
  `sorted(xs, key=a)`, fica para o item 43.
- `abs(x)`, `+x` e `~x` chamam `__abs__`, `__pos__` e `__invert__`.
- `round(x)` e `round(x, None)` chamam `__round__` sem argumento, e
  `round(x, n)` com `n`. O `n` tem de ser um `int`, e um `n` objeto com
  `__index__` fica recusado, porque o CPython o passa sem converter.
- `reversed(x)` chama `__reversed__`.
- `del x[k]` chama `__delitem__`, com `x` antes de `k`. Uma fatia como
  índice fica recusada, porque o compilador não tem o objeto `slice`.
- `int(x)` chama `__int__`, e sem ele `__index__`. `float(x)` chama
  `__float__`, e sem ele `__index__`. A escolha vale para a classe
  exata, num braço do despacho para cada classe, porque uma base pode
  ter só `__index__` e a subclasse `__int__`. Uma classe com `__trunc__`
  continua recusada, e assim o `int` nunca chega a ele.

O `check_special` de `lower/class.rs` ganha a forma de cada nome novo.
`__abs__`, `__pos__`, `__invert__` e `__reversed__` tomam só `self` e dão
qualquer tipo. `__int__` e `__index__` dão `int`, e `__float__` dá
`float`. `__delitem__` toma `(self, k)` e dá `None`. `__call__` e
`__round__` tomam qualquer parâmetro. O `check_override` vale como para
os outros métodos.

O `-> int` deixa um `__int__` ou um `__index__` devolver um `bool`, e o
CPython então usa o `int` exato e escreve um `DeprecationWarning`. O
`-> float` deixa um `__float__` devolver um `int`, e o CPython lança
`TypeError: F.__float__ returned non-float (type int)`. O compilador não
escreve avisos e não distingue o `int` de um `float` num `float` do
programa, e por isso recusa um `return` que o checker tipa como `bool`
num `__int__` ou num `__index__`, e como `int` ou `bool` num
`__float__`.

#### `__index__` e `__float__` num argumento

O `__index__` vale onde o checker aceita um `SupportsIndex`, como o
índice de uma lista, de uma tupla e de um `str`, os limites de uma fatia,
`range`, `hex`, `oct`, `bin`, `chr` e os métodos das cópias do prelude,
como `xs.pop(x)`. Não há um ponto só de ligação a um `int`, e por isso a
conversão fica no `int_value` de `lower/expr.rs`, que o índice, a fatia,
o `range` e o `chr` já usam, e o `arguments_with`, a ligação genérica do
prelude, a ligação de um método de cópia e o `call_operator` o chamam
quando o parâmetro é `int` e o argumento é um objeto. A conversão roda
depois de todos os argumentos, como no CPython, e `range(I(1), g(5))`
roda `g` antes de `__index__`.

Do mesmo jeito, o `float_value` converte um objeto num parâmetro
`float`, como em `math.sqrt(x)`, com `__float__` e sem ele `__index__`.
`math.floor`, `math.ceil` e `math.trunc` de um objeto com `__float__`
convertem e arredondam, como o CPython faz quando a classe não tem
`__floor__`, `__ceil__` ou `__trunc__`.

`xs * x` e `x * xs`, com `xs` uma lista, uma tupla ou um `str`, repetem
pelo `__index__` de `x`. O checker tipa a expressão como a repetição
mesmo quando a classe de `x` tem `__mul__` ou `__rmul__`, que o CPython
chama antes, e por isso o compilador recusa a repetição quando alguma
classe que `x` pode ser tem um desses métodos.

#### Os deslocamentos e o `@`

`<<`, `>>` e `@` entram na tabela `ARITH` de `lower/special.rs`, com os
métodos refletidos `__rlshift__`, `__rrshift__` e `__rmatmul__`, os de
atribuição `__ilshift__`, `__irshift__` e `__imatmul__`, e as entradas
de `arith_methods`, `inplace_method` e `operator_symbol`. O código de um
`Op` é a posição na tabela, e as comparações andam 3 posições. O teste
`each_operator_has_its_code` passa a usar `ARITH.len() + COMPARE.len()`.
O protocolo de `binary_op` e `inplace_op` do prelude vale para os três
sem mudança.

#### `NotImplemented`

Um método de operador do programa pode devolver `NotImplemented`. Isso
vale para os métodos de `ARITH`, os refletidos, os de atribuição e os
de comparação. O nome `NotImplemented` baixa para o `Expr::NotImplemented`
que o prelude já usa, um valor uniforme, e só num `return NotImplemented`
direto. Um `return a if c else NotImplemented` fica recusado.

Quando um método de um nome tem `return NotImplemented` em alguma classe
de uma hierarquia, todo método desse nome na hierarquia ganha um
resultado uniforme. Assim o `check_override` continua a exigir o mesmo
resultado na base e na subclasse, e o `check_special` aceita um
resultado uniforme num `__eq__` ou numa ordem que pode dar
`NotImplemented`. O valor do operador é a junção dos resultados
declarados, sem `NotImplemented`, que o `function_info` dá, porque
`binary_op`, `inplace_op` e `richcompare` nunca devolvem o singleton.

O `special.rs` supõe em três pontos que um método do programa nunca dá
`NotImplemented`, e cada um passa a olhar se o método pode dá-lo.

- O `skips` do `special_arith` pula o `__add__` quando a classe tem
  `__iadd__`. Com `NotImplemented`, o `+=` passa ao `__add__` e depois ao
  `__radd__` do outro operando.
- O `reaches_reflected` só deixa chegar ao refletido quando o operando
  da esquerda não tem o método direto. Com `NotImplemented`, `A() < B()`
  com o `__lt__` de `A` dando `NotImplemented` chama o `__gt__` de `B`.
- O `finish` do `operator_arm` dá o `not` do `__eq__` para um `!=` sem
  `__ne__`. Com `NotImplemented`, ele passa o singleton adiante. Assim
  `A() != B()` chama o `__eq__` de `A`, depois o de `B`, e nega o
  resultado, e só no fim compara a identidade.

O refletido de uma subclasse vem antes na comparação mesmo sem
redefinir o método, e na aritmética só quando a subclasse o redefine. O
`first` de `special.rs` já segue essa regra.

O nome `NotImplemented` fora do `return` de um método de operador fica
recusado. Fica recusada também a chamada direta de um método de
operador que pode dar `NotImplemented`, como `a.__eq__(b)`, e a de um
método de operador que a classe herda de `object`, como `q.__lt__(q)` e
`super().__eq__(o)`, porque o checker tipa a chamada pelo resultado
declarado e o valor pode ser o singleton.

#### Fora do item

- O `print`, o `repr`, o `id` e o `hash` de uma função e de um método
  ligado, e o objeto com `__call__` como `Callable`, no item 43.
- O `reversed` e o `for` pelo protocolo de `__len__` e `__getitem__`, o
  `__trunc__`, o `__floor__`, o `__ceil__` e o `__divmod__`, o
  `NotImplemented` fora do `return` e a chamada direta de um método de
  operador que pode dá-lo, na tabela "O que fica de fora".
- O `id` de um valor sem referência ou de uma tupla, também na tabela.
- O `del` de um item de lista, de `dict` e de uma fatia, e o
  `__delitem__` com uma fatia, na parte 7h.
- O `hash` de identidade de uma exceção, na parte 7h.
- O `hash` de uma dataclass `frozen` com campos `int`, que passa dos 31
  bits e para o programa, até a fatia 8.

#### Os testes

Os testes dos métodos de operando e de `NotImplemented` ficam em
`special.rs`, os do `repr` em `repr.rs` e os do `hash` e do `id` em
`classes.rs`, com o CPython como oráculo.

- Uma subclasse herda o método de operando da base, e a chamada por um
  valor da base despacha pela classe exata.
- `__call__` com um argumento nomeado, com um default e com a
  assinatura da subclasse.
- `__delitem__` que guarda a chave, e a ordem de `x` e `k`.
- `round(x)`, `round(x, None)` e `round(x, 2)`.
- `int(x)` e `float(x)` com só `__index__`, e uma base com `__index__` e
  uma subclasse com `__int__`.
- `__index__` em `xs[x]`, `t[x]`, `s[x]`, `xs[x:]`, `range(x)`,
  `hex(x)`, `bin(x)`, `oct(x)`, `chr(x)`, `xs * x`, `x * "ab"` e
  `xs.pop(x)`, e a ordem de `range(I(1), g(5))`.
- `math.sqrt(x)` com `__float__` e com só `__index__`, e `math.floor(x)`
  com `__float__`.
- `a << b`, `b >> a` pelo refletido, `a <<= b` com e sem `__ilshift__`,
  `M(2) @ M(3)`, `a @= b` e `__rmatmul__`.
- `V(1) == 2` e `2 == V(1)` com `__eq__` que dá `NotImplemented`, `V(1)
  != 2` sem `__ne__`, `A() != B()` com os dois `__eq__`, a ordem que
  lança o `TypeError`, `A() < B()` pelo `__gt__` de `B`, o `+=` que cai
  no `__add__`, o refletido de uma subclasse numa comparação e numa
  conta, e uma subclasse que dá `NotImplemented` sobre uma base que não
  dá.
- `print(P())`, `str(P())`, `repr(P())`, `print([P()])`, uma classe só
  com `__str__` dentro de uma lista, `@dataclass(repr=False)`,
  `print(hex(id(p)) in repr(p))`, `print(enumerate(xs))` e os
  iteradores de `map`, `filter`, `zip`, `reversed`, `range`, lista,
  `dict` e `set`.
- `{A(), A()}` com dois objetos, `d[a]` com `a` como chave, `hash(a) ==
  id(a) >> 4`, `id(a) != id(b)`, `id(xs)` de uma lista, `@dataclass(eq=
  False)` num `set`, um valor `P | int` e uma `list[object]` escritos e
  postos num `set`, uma base e uma subclasse no mesmo `set`, `hash(A)`,
  `id(A) == id(A)`, `{int, A}`, `{A: 1}`, `{Cor}` e `hash(Cor)`.
- As recusas de `id(1)`, de `id(t)` de uma tupla, de `id(x)` com `x:
  object`, de `NotImplemented` fora do `return`, de `a.__eq__(b)`, de
  `q.__lt__(q)`, de `reversed(x)` sem `__reversed__`, de uma classe com
  `__trunc__`, de `del x[a:b]`, de `id(f)`, de `round(x, I(2))`, de `xs *
  x` com `__rmul__`, e de um `__index__` que devolve `True` e de um
  `__float__` que devolve `1`.

#### Os commits

1. `compiler: replace the address of a repr in the test output`, nos
   testes de `run/` e nas sondas.
2. `compiler: give each object a lazy identity for id`
3. `compiler: write the address in the default repr of an object`
4. `compiler: write the address in the repr of a prelude iterator`
5. `compiler: hash an object without __eq__ by its identity`
6. `compiler: take the hash and the id of a class object`
7. `compiler: call __call__ of an object`
8. `compiler: call __abs__, __pos__ and __invert__ of an object`
9. `compiler: call __index__ of an object in an int argument`
10. `compiler: call __int__ and __float__ of an object`
11. `compiler: call __float__ of an object in a float argument`
12. `compiler: call __round__ of an object`
13. `compiler: call __reversed__ of an object in reversed`
14. `compiler: call __delitem__ of an object in del`
15. `compiler: add <<, >> and @ to the operators of an object`
16. `compiler: lower NotImplemented in an arithmetic method`
17. `compiler: follow NotImplemented of __eq__ and of an order`

Cada commit tira das sondas as que passam a dar a saída do CPython, e
o primeiro muda as etiquetas das sondas que vão para outro item. O 16
cobre os operadores de `ARITH` e o `+=`, e o 17 as comparações, o `!=`
e as recusas das chamadas diretas. O 9 vem antes do 10, que usa o
`__index__` como alternativa.

Na implementação, o `default_repr` virou a intrínseca `identity`, que dá
o número do objeto, e a função `address` do módulo `format` do prelude,
que escreve os dígitos hexadecimais do número seguidos de um 0. Assim o
endereço nunca passa por um `int` de mais de 31 bits. O `Program` diz se
o campo da identidade entra no `$Obj`, por um sinal que a lowering liga
ao gerar um `Expr::Identity`, sem uma busca na IR pronta. O commit 6
ficou só com o `id`, porque o `hash` de um objeto de classe já saía do
commit 5, e o `id` aceita também um valor de `type[A]`.

O `__index__` converte na ligação dos argumentos do prelude, que serve à
chamada de um builtin, de um método de cópia e de uma função genérica, e
no `call_special`, que serve ao índice de uma lista. Uma fatia com passo
converte o passo antes dos limites, como o `PySlice_Unpack`. O índice de
`xs[i] += 1` converte duas vezes, uma para o `__getitem__` e outra para
o `__setitem__`. O `+=` numa fatia com um limite desses fica recusado,
porque o CPython também converte duas vezes. O `__float__` converte no
`math_number`, e não no `float_value`, porque os operadores nunca
chegam a ele com um objeto.

O checker tipa `a + b` pelo método da esquerda, e com `NotImplemented` o
valor pode vir do refletido da direita. Por isso um refletido que dá
outro tipo fica recusado quando algum método do operador pode dar
`NotImplemented`. A chamada de um objeto de uma união de classes com
`__call__` fica recusada. A chamada `self.f(1)` de um campo que guarda
o objeto, ou uma função, chama o valor do campo. Um atributo da classe
só entra quando guarda um objeto, porque o CPython liga a função dele ao
objeto. Três commits entraram no caminho: a mudança
das etiquetas das sondas virou um commit próprio, o lugar de um campo
que pode não ter valor passou a contar o campo da identidade, e os
dígitos do `round` de um número passaram a aceitar o `__index__`.

### O item 41

O pygments usa do item o `Protocol` com métodos, no `Writer`, e o `...`
como corpo. O item entra agora só com essas duas coisas. O `Protocol` com
`__call__`, que o `Callback` usa, entra logo depois do item 44, porque a
função que o `bygroups` devolve é um `def` interno com default. O `abc` e
o `from __future__ import annotations` vão para o resto da fatia, com o
que a revisão achou, na subseção "Para depois".

#### A declaração

O `class_info` do fork tira `Protocol` e `Generic` do MRO, mas o
compilador não trata a classe, e `class P(Protocol)` cai hoje na recusa
"a class other than a dataclass or an Enum". O `declare_class` ganha um
ramo para o protocolo antes do `program_base`, e `Protocol` entra nos
nomes de `typing` que o import aceita. O protocolo vai para uma tabela
própria, com um id `Copy`, e não vira classe com id nem struct.

O corpo aceita a docstring da classe e métodos de instância. O corpo de
cada método nunca roda, porque nenhuma classe herda do protocolo, então
o compilador não o registra nem gera código para ele, seja qual for. Um
método com `@overload` também vale. Um default de um método do protocolo
é avaliado na definição pelo CPython, e por isso só um literal, `None` ou
`...` é aceito como default. Fica recusado, cada caso com a sua
mensagem:

- o protocolo genérico, como `class P[T](Protocol)` ou `Protocol[T]`,
  que espera o item 39;
- o protocolo que estende outro protocolo;
- a classe que declara um protocolo como base, como `class B(Writer)`,
  que hoje cairia na recusa do Enum e passa a ter a sua;
- um atributo, um `property`, um `staticmethod` ou um `classmethod` no
  corpo;
- um método especial, como `__iter__` ou `__len__`, que a sintaxe usa
  sem passar por `w.m()`, inclusive o `__call__`, até a parte do
  `Callback`;
- um método cujo nome uma classe do prelude que o valor uniforme guarda
  também tem, como `upper` do `str`, `append` da lista, `get` do `dict`
  ou `bit_length` do `int`, porque um desses valores satisfaria o
  protocolo sem ter braço;
- o nome do protocolo como valor, inclusive em `isinstance`, com ou sem
  `@runtime_checkable`, e a chamada `Writer.write(w, s)`;
- a leitura `w.write` sem chamada, que dá um método ligado e espera o
  item 43.

#### O valor

O checker dá a um valor do protocolo a forma `Shape::Instance` da classe
do protocolo. O `rep_of` passa a dar `Rep::Uniform` a ela, como dá a
`Iterable[T]`. Um objeto de classe vira o valor uniforme pelo `widen`, e
`Writer | None` fica no mesmo valor uniforme pelo `join`.

O protocolo entra no `holds_any_class`, ao lado do `object`, e o
`classes_in` dá para ele as classes que ganham braço. Assim a verdade de
`if not outfile:`, que o `pygments/__init__.py` faz, chama o `__len__` ou
o `__bool__` da classe, e o `print`, o `str`, o `repr`, o `==` e o
`hash` de um valor do protocolo seguem a classe do objeto. O `hash`
segue o caso do `object`. O `always_object` passa a aceitar o protocolo,
para que `w is v` valha.

#### A chamada

A chamada `w.write(s)` sobre um valor do protocolo entra pelo
`method_call_on` de `compiler/src/lower/prelude.rs`, depois do teste do
`structure`, e segue o caminho de `compiler/src/lower/structural.rs`. A
chave `Call` ganha `Kind::Protocol` com o id do protocolo e
`Method::Protocol` com o índice do método nele, os dois `Copy`. A função
gerada recebe o valor uniforme e os argumentos e é escrita pelo
`define_later`, quando o compilador já conhece todas as classes do
programa. Ela tem um braço para cada classe que ganha braço, e o
`switch` termina em `Stmt::Unreachable`.

Ganha braço a classe do programa que satisfaz o protocolo, e cada classe
que descende dela, porque um objeto da subclasse chega por uma variável
da base. O fork ganha a consulta `satisfies(model, class, protocol)`,
com os dois `class` do programa, pelo mesmo caminho do `class_info`. Ela
pergunta ao `ty` se uma instância da classe é atribuível ao protocolo.
As cópias do prelude e as classes de tupla não têm classe do checker e
nunca ganham braço, o que a recusa dos nomes do prelude garante.

O braço converte cada argumento para o parâmetro do método da classe e o
resultado para a `Rep` da chamada, como o `dispatch_body` faz. Assim
`write` com `-> object` no protocolo aceita o `-> None` do
`_StringWriter` e o `-> object` do `_Output` do latexminted. Quando a
chamada omite um parâmetro com default, o braço completa os argumentos
com o `Load Global` dos defaults da assinatura do método da classe,
como a chamada direta faz, e o default é o da classe, como no CPython.
O `arm_call` de hoje corta os parâmetros que faltam e não serve. Um
argumento com nome fica recusado, como diz o item 44. Uma classe que satisfaz o
protocolo com um `staticmethod` ou um `classmethod`, ou cujo braço não
converte, é recusada no nó da primeira chamada, e nunca fica de fora do
`switch`.

#### O `...`

O `...` vira uma instrução que não faz nada, o que resolve as sondas
`ellipsis_stmt` e `class_docstring_ellipsis`. Uma função comum com corpo
`...` e retorno que não é `None` continua recusada pelo checker. O
`overload` já funciona, e a sonda `overload` continua no teste.

#### Os testes

Os testes de `compiler/tests/run/` comparam com o CPython:

- o `Writer` com duas classes, uma com `-> None` e outra com `-> object`,
  um parâmetro só posicional, uma `Writer | None` com `if not w:` e uma
  classe com `__len__`, e um parâmetro do protocolo reatribuído com um
  objeto de classe, como o `latex.py` faz;
- um método da classe com um parâmetro a mais com default, que a chamada
  pelo protocolo omite;
- um protocolo com dois métodos, chamado de dentro de uma função e de um
  método, uma subclasse que chega pela variável da base, e um `Enum` que
  satisfaz o protocolo;
- o protocolo como campo de dataclass, com `==` e `repr`, como item de
  lista e de `dict` e como retorno;
- `print`, `repr`, `hash` e `is` de um valor do protocolo.

Os testes de recusa cobrem cada caso da lista da declaração e as
classes da chamada. Cada commit tira do teste das sondas as que resolve.
O 1 tira a `ellipsis_stmt` e a `class_docstring_ellipsis`, e o 4 tira a
`protocol_ellipsis`, a `protocol`, com uma `list[TemArea]`, e a
`protocol_fixed`.

#### Os commits

1. `compiler: lower ... as a statement that does nothing`
2. No fork do `ty`, `add satisfies to the lowering`, e aqui o
   `cargo update -p ty_python_semantic`.
3. `compiler: declare a class of Protocol and give it a uniform value`,
   com as recusas da declaração, o `holds_any_class` e o `always_object`.
4. `compiler: call a method of a Protocol by the classes that satisfy it`

#### O que a implementação mudou

A chamada não ganhou uma função gerada pelo `define_later`. As classes
que satisfazem o protocolo são classes do programa, que o compilador
conhece todas antes de baixar o código, então a chamada guarda o objeto
e os argumentos e faz ali mesmo um `Stmt::Switch` completo pela classe
exata, com um braço para cada classe que satisfaz, inclusive as
subclasses. O braço não estreita o resultado para o tipo que o checker
dá à chamada, que é o do método do protocolo, e por isso o `call_self`
se dividiu em `self_call`, que monta a chamada, e o `call_result`. A
recusa dos nomes dos tipos do prelude virou a consulta
`builtin_satisfies` do fork, que pergunta se uma instância de `str`, de
um número, de `list`, de `dict` e dos outros tipos sem `class` satisfaz
o protocolo. Uma chamada sobre um protocolo que nenhuma classe satisfaz
é recusada. O `/` nos parâmetros de um método de classe espera o item
44, e o `_StringWriter` do pygments depende dele.

#### O `Protocol` com `__call__` e a união fechada

O desenho dos dois está na seção "Os itens 27 e 50", que os trouxe junto
com os métodos especiais num `Protocol`.

#### Para depois

O `abc` e o `__future__` ficam no resto da fatia, e a revisão achou o
que o desenho deles precisa resolver:

- O `ty` recusa `Forma()` de uma classe abstrata, e o `TypeError` só
  sai pela classe como valor, como `c()` com `c: type[Forma]`. O CPython
  o lança no `object.__new__`, depois dos argumentos e antes de qualquer
  `__init__` e de toda `default_factory`, e por isso o teste fica no
  braço do `class_value_call`, depois de "X() takes no arguments". Os
  nomes da mensagem seguem a ordem de `sorted`, com `'Zeta'` antes de
  `'area'`.
- Um `@abstractmethod` numa classe que não descende de `ABC` não tem
  efeito no CPython. O `abstractmethod` sob `property`, `staticmethod`
  e `classmethod` entra na lista de abstratos.
- Um método abstrato com corpo `...` cai hoje na recusa "a function
  that may end without a return". Chamado por `super()`, ele devolve
  `None` mesmo com `-> float`.
- `ABC` é uma classe de verdade no MRO, e o `has_no_base` e o
  `program_base` precisam pulá-la. `isinstance(x, ABC)` dá `True`, e
  `class C(ABC, Enum)` dá `TypeError: metaclass conflict`.

### O item 43

O pygments usa do item três coisas. Um método ligado de um objeto do
programa como valor, em `translate = self._translate_parts` do
`HtmlFormatter` e em `self._make_setting(self.set_test_template)` do
lexer do Robot Framework. Um builtin como função do `map`, em
`map(str, allowed)` do `util`. Um método de `str` como função do `map`,
em `map(str.lower, KEYWORDS)` do lexer do Postgres. Ele não usa o
`repr`, o `id`, o `hash` nem o `print` de uma função, e nenhuma classe
dele define `__call__`. O item entra só com as três coisas, como o item
41, e o resto vai para "Fora do item".

#### O método ligado

`obj.m`, com `obj` um objeto de uma classe do programa e `m` um método
de instância, fora da posição de chamada, dá um valor `Rep::Func` com a
assinatura de `m` sem o `self`. Hoje o `rep_of` não tem braço para o
`Shape::BoundMethod`, e o acesso cai em "this attribute of an object".
O braço novo vale só quando o `obj` tem a `Rep::Object` de uma classe
do programa, ou a `ObjectOrNone`, que passa pelo `not_none` como no
`call_method`, para que o `None` lance o `AttributeError` no acesso. O
acesso entra no `object_attribute`, antes do `field_of`. O mesmo shape
vem de `a.c` de um `classmethod`, de `xs.append` e de `s.lower`, que
ficam recusados.

O valor é um closure com o objeto como a captura 0. O código dele chama
o `method_slot` de `m` na classe estática do `obj`, pelo
`receiver.rep().class()`, com um `Expr::Call` como o do `value_of`. O
slot despacha pelas subclasses, e o método confere o limite de recursão
e tem o quadro do traceback. O CPython liga o método da classe exata do
objeto no acesso, e a classe de um objeto não muda, então o slot dá o
mesmo método na chamada. O objeto roda uma vez, no acesso, como no
CPython. O código fica em cache por `(classe, m)`. Um campo com o nome
de um método, que tomaria o lugar dele no objeto, o checker já recusa.

O valor de um método ligado é visível ao programa, e o CPython dá
`a.m == a.m` igual a `True`, `a.m is a.m` igual a `False` e
`type(a.m)` igual a `method`. O closure de um método ligado ganha um
tipo próprio, subtipo do closure da assinatura, com o nome do método
como um `int` do nome internado além do objeto. Dois métodos ligados
são iguais quando têm o mesmo objeto e o mesmo nome, porque a classe do
objeto fixa o método. O `==` de duas `Rep::Func`, hoje uma comparação
de referências, e o `==` de dois `Uniform` passam a testar esse
subtipo, o que cobre a lista, o `in`, o `index` e o `__eq__` de uma
dataclass com um campo `Callable`. O `type` de uma `Rep::Func` deixa de
ser fixo e dá `method` para esse subtipo.

Ficam recusados, com "a method of this kind as a value": um método com
default, com parâmetro só nomeado, com `*args` ou com `**kwargs`, um
método que pode devolver `NotImplemented`, um método especial, o
`__init__`, um método de um membro de `IntEnum` ou de `StrEnum`, que têm
a `Rep::Int` e a `Rep::Str`, e o `staticmethod` e o `classmethod` lidos
por um objeto ou pela classe, que hoje caem em "this attribute". Um
`obj` cujo valor é uma união ou um protocolo fica recusado com "a
method of a value of these classes as a value", porque o valor de um
protocolo espera a união fechada.

#### O builtin como função do `map`

Um builtin como valor só vale onde o valor não chega ao programa: a
função do `map` com um iterável só, a do `filter` e o `key` do
`sorted`, do `min`, do `max` e do `list.sort`. Ali o valor não pode ser
comparado, guardado nem passado adiante, e por isso o `str` como função
não precisa ser o objeto da classe `str`, que o CPython dá em
`g = str; g is str`. O checker dá o mesmo `Shape::Class(str)` em
`map(str, xs)` e em `print(int)`, e por isso a escolha fica num
`func_arg` chamado nesses lugares (`consumer.rs`, `iterators.rs`). Um
builtin num outro lugar, como `f = len` e `apply(str, 3)`, fica
recusado com "this builtin as a value".

O valor é uma função do prelude, escolhida pelo tipo estático do item
do iterável, e convertida pelo `adapt_func` para o tipo que o lugar
espera. As funções ficam num módulo novo, `values.py`, que entra no
`FILES` do crate do prelude, com o nome do builtin, o tipo do
parâmetro e o sufixo `_value`, como `int_of_str_value`. O nome do
próprio builtin chamaria a função dentro do corpo. O caminho é o
`prelude_named` seguido do `value_of`, que passa a `pub(super)`, porque
o `func_value` só lê as funções do módulo.

```python
def str_value(x: object) -> str:
    return str(x)


def int_of_str_value(x: str) -> int:
    return int(x)
```

O parâmetro da função tem de ter a rep do item, nunca uma mais
estreita. Os tipos do `Callable` dos genéricos do prelude viram
`Uniform`, e o `adapt_func` estreita o `Uniform` sem site, então um
`int_of_str_value` sob `map(int, [1.5])` pararia o programa. A lista é
esta, e um par fora dela fica recusado:

- `str`, `repr` e `bool` de qualquer item, com `object`;
- `len` de `str`, `list`, `tuple`, `dict` e `set`;
- `abs` de `int` e `float`;
- `int` e `float` de `str`, `int` e `float`;
- `ord` de `str` e `chr` de `int`.

O `hash` fica de fora, porque devolve a `Rep::Hash` e o CPython sorteia
o `hash` de uma `str`. O `map` com dois iteráveis, como
`map(int, xs, bases)`, fica recusado. A função do prelude não tem
quadro no traceback, como o builtin do CPython, e o teste confere o
traceback de `list(map(int, ["x"]))`, de `ord("ab")` pelo `map` e de um
`sorted` com `key=len`.

#### O método de `str` como função do `map`

`str.lower`, nos mesmos lugares, vira o valor da função `lower` de
`str.py` do prelude, que já recebe a string como primeiro parâmetro.
Hoje o acesso cai no `class_value_attribute`, pelo braço do
`Shape::Class` em `expr.rs`, e o `func_arg` vem antes. Ficam recusados,
com "this method of str as a value", o `join`, que o `bound_call` trata
à parte, um método com default, como `strip`, um método genérico, e um
método cuja função no prelude tem um parâmetro mais estreito que o
stub, como o `startswith` com tupla. O `s.lower` como valor, o
`str.lower` fora desses lugares e o método de `int`, de `float`, de
`list` e de `dict` ficam recusados com "a method of this type as a
value".

#### O resultado mais largo

A atribuição `f: Callable[[int], int | None] = dobro` já funciona, com
`f is dobro` igual a `True`. O item traz o teste dela, que faltava,
num módulo, numa função e como argumento.

#### Fora do item

- O `repr`, o `str`, o `print`, o `id` e o `hash` de uma função e de um
  método ligado. Já são recusados, e ficam na tabela "O que fica de
  fora", porque o pygments não os usa.
- O objeto com `__call__` como `Callable`, com o `Protocol` com
  `__call__` e a união fechada, depois do item 44.
- A chamada de um builtin por um valor de classe, como `t = type(x)` e
  `t("3")`, com o `**options` da chamada por valor de classe no item 44.
- O builtin e o método de `str` como valor fora da função do `map`, do
  `filter` e do `key`, o método de um objeto do prelude e o método de
  um valor de união ou de protocolo.

#### Os testes

Com o CPython como oráculo:

- o método ligado guardado numa variável, num campo e numa lista,
  passado a uma função como `self.m`, com uma subclasse que sobrescreve
  o método, um objeto que roda uma vez com efeito, e um receptor
  estreitado de `A | None`;
- o método ligado de uma dataclass, de um `NamedTuple` e de um membro
  de `Enum`;
- o `==`, o `is`, o `in`, o `==` de listas e de dataclasses e o `type`
  de métodos ligados, e o `bool` e o `if` de uma função;
- o `map`, o `filter` e o `key` com cada par da lista, e os tracebacks;
- o `map(str.lower, xs)`;
- o resultado mais largo.

Um teste de recusas com cada mensagem nova, no lugar dela, e um com as
operações já recusadas sobre uma função, como o f-string, o `hash`, o
`sorted` sem `key` e o `__name__`. As sondas `bound_method_ann`,
`bound_method_value`, `key_len` e `l0_sorted_keylen` passam de
`Unsupported` para o que o CPython dá.

#### Os commits

1. `compiler: test a function value with a wider result`
2. `compiler: lower a bound method of a program class as a value`, com
   o subtipo, o `==` e o `type`.
3. `compiler: lower a builtin as the function of map and filter`, com o
   `values.py` e o `key`.
4. `compiler: lower a method of str as the function of map`

### O item 44

O pygments usa do item estas coisas:

- o `**options: OptionValue` em 121 `__init__`, repassado com
  `Lexer.__init__(self, **options)`, `super().__init__(HtmlLexer,
  VelocityLexer, **options)`, `cls(**options)`, `_other(**d)`,
  `lexer.__class__(**d)`, `_root_lexer(**options)` e
  `lexers[nome](**opts)`;
- o `/` no `__init__` do `DelegatingLexer`, com `**options`, em
  `regex.group` e no `write` do protocolo do `formatter`;
- o `*args: str` em `combine`, `allexcept`, `combined` e
  `_shortened_many`, e o `*args: _TokenType | Callback | None` do
  `bygroups`;
- o parâmetro só nomeado, em `using(_other, *, state=None, **kwargs)`;
- o default num `def` interno, em `def callback(lexer, match, ctx:
  LexerContext | None = None)` do `using` e do `bygroups`.
- o override de um método com default, como o `get_style_defs(self,
  arg='')` do `LatexFormatter` e o `get_tokens_unprocessed` do
  `ExtendedRegexLexer`, que entra no item como o usuário decidiu em
  2/dez/2026.

O pygments não usa um default num `lambda` nem o `print` com `sep` e
`end`. Os dois entram assim mesmo, porque o aluno do nível 0 escreve
`print("a", end="")` e o default de um `lambda` sai do mesmo mecanismo
do default de um `def` interno. O pygments também não usa um decorador
de função, e por isso os decoradores vão para "Fora do item", ao
contrário do que dizia a lista do item.

Os construtores com `**options`, o `/` e as funções com `*args: str`
rodam logo depois do item. Os callbacks com default têm `yield`, e só
rodam depois dos geradores, como o `using` e o `bygroups`, que os
devolvem.

#### Os parâmetros na ordem do checker

O `ty` numera os parâmetros assim: os só posicionais, os comuns, o
`*args`, os só nomeados e o `**kwargs`. O `call_bindings` dá esse
índice, e o `function_info` dá uma entrada para cada um. `params_of` dá
hoje só os comuns e os só nomeados, como `&ParameterWithDefault`, que não
guarda o `*args`. O `signature` junta `func_params` com os parâmetros do
`function_info` pela posição, e com `def f(a, *args, k)` o `k` ficaria com
o tipo do `args`.

`params_of` passa a dar todos os parâmetros na ordem do `ty`, cada um com
o seu tipo: só posicional, comum, `*args`, só nomeado ou `**kwargs`. Os
cerca de 25 lugares que o chamam passam pela troca no mesmo commit, que
não muda o que o compilador aceita, porque o `check_params` ainda recusa
o que é novo. Entre eles estão o `def_scope`, o `declare_cells`, os
defaults do `declare_func` e do `default_values`, as anotações do
`stmt.rs` e do `closure.rs`, o `param_bindings`, o `bound_call`, o
`prelude_for`, o `protocol.rs` e o `overload`. Um teste confere que o
`Sig` de cada `def` do corpus e do prelude tem tantos parâmetros quanto o
`function_info`.

#### O `/`

O receptor de um método passa a ser o primeiro parâmetro na ordem do
`ty`, no `signature`, no `init.rs` e no `class.rs`, que hoje leem
`args.first()`. O `class_value.rs` deixa de recusar o `__init__` com `/`,
que o `DelegatingLexer` usa, e o braço do protocolo aceita o `/` do
`write`. Cada busca de um argumento nomeado pelo nome deixa de fora os
parâmetros só posicionais, no `call.rs`, no `class.rs` e no `prelude.rs`.
O CPython manda para o `**kwargs` um nome de parâmetro só posicional
passado com nome, e assim `def g(a, /, **kw)` aceita `g(1, a=2)`, com
`kw` igual a `{'a': 2}`. Sem `**kwargs`, o checker recusa a chamada,
como o CPython.

#### `*args`, `**kwargs` e os parâmetros só nomeados, com a ligação conhecida

Dentro da função, o `ty` dá `tuple[T, ...]` a `args` e `dict[str, T]` a
`kw`, e o compilador já tem a `Rep` dos dois. O `Sig` guarda essas
`Rep`.

Numa chamada sem `*xs` e sem `**d`, cada argumento tem um parâmetro só, e
a ligação é conhecida. Ela tem hoje três caminhos, e os três passam a
juntar os argumentos a mais:

- a função do módulo, pelo `arguments_with`, com o índice do
  `call_bindings`;
- o método, o `__init__` e o `super`, pelo `param_bindings` e pelo
  `bindings_by_name`, que ligam pelo nome;
- o builtin do prelude, pelo `bound_call`.

Os argumentos ligados ao `*args` viram uma tupla, e os nomeados ligados
ao `**kwargs` viram um `dict` com a ordem da chamada, como no CPython.
Sem argumento, o `*args` recebe a tupla vazia e o `**kwargs` um `dict`
novo. O `order` de hoje liga um argumento a um parâmetro, e não serve
quando os argumentos do `**kwargs` ficam separados na fonte, como em
`f(a=g(), extra=h(), b=k())`. Nesse caso cada argumento vai para uma
variável escondida, na ordem da fonte, como o `hold_args` já faz no
`class_value.rs`, e a tupla e o `dict` saem dessas variáveis. Uma função
redefinida, que passa pelo `redefined_call` sem a ligação do checker,
usa a ligação em tempo de execução quando tem `*args` ou `**kwargs`.

#### A ligação em tempo de execução

Uma chamada com `*xs` ou com `**d` não tem ligação conhecida. O `ty`
liga um `*xs` de tamanho desconhecido a todos os parâmetros posicionais
que sobram, e dá uma ligação vazia ao `*xs` de `f(1, *xs, 3)`. O
compilador segue então o algoritmo do CPython, com a avaliação do
CPython:

- os argumentos posicionais rodam primeiro, na ordem da fonte, com cada
  `*xs` percorrido na hora, e só depois os nomeados, mesmo os escritos
  antes de um `*xs`, como em `f(k=p(1), *[p(2)])`;
- quando o único argumento posicional é um `*xs`, o valor roda na hora,
  mas a tupla só é montada depois dos nomeados, e um nomeado que muda a
  lista muda a tupla;
- os nomeados e os `**d` entram num `dict[str, object]`, na ordem da
  fonte, por uma função do prelude que lança o erro de chave repetida no
  momento da junção, antes dos argumentos seguintes. A literal
  `{"k": v, **d}` sobrescreve a chave repetida e não serve.

Os posicionais formam uma `Tuple[object]`, com o `list_of_items` sobre
os argumentos da chamada. Uma função gerada para cada `def`, a ligadora,
recebe a tupla e o `dict` e chama a função com os argumentos na ordem dos
parâmetros. O parâmetro posicional `i` recebe o item `i`. O parâmetro
comum sem item recebe a chave do seu nome, que sai do `dict`, ou o
default. Os itens a mais vão para o `*args` e as chaves a mais para o
`**kwargs`, por uma função genérica do prelude que estreita cada valor
para uma `Tuple[T]` e um `Dict[str, T]` novos. Cada parâmetro passa pela
conversão de `Uniform` para a sua `Rep`, com o site da chamada.

Os erros seguem a ordem do CPython:

1. as chaves do `dict`, na ordem dele, onde a primeira que falha decide
   entre `f() got multiple values for argument 'a'` e `f() got an
   unexpected keyword argument 'c'`, e o erro do só posicional, `g() got
   some positional-only arguments passed as keyword arguments: 'a, b'`,
   ganha de uma chave desconhecida;
2. `f() takes 2 positional arguments but 3 were given`, com as variantes
   `takes from 1 to 2 positional arguments`, `takes 1 positional
   argument`, `takes 0 positional arguments but 1 was given` e `but 2
   positional arguments (and 1 keyword-only argument) were given`;
3. `f() missing 1 required positional argument: 'b'`, com a lista
   `'a', 'b', and 'c'` e `'b' and 'c'`;
4. `f() missing 1 required keyword-only argument: 'k'`, com a mesma
   lista.

O nome é o nome qualificado do `def` que roda. O `self` conta nos números
de um método, como em `C.m() takes 2 positional arguments but 3 were
given`, e um `__init__` herdado dá o nome da base, como
`B.__init__() missing ...`. Uma classe sem `__init__` dá `E() takes no
arguments` quando a tupla ou o `dict` não estão vazios. O erro de chave
repetida vale também para `a=1, **d`, e nomeia o objeto chamado com o
módulo: `__main__.f()`, `__main__.C.m()` para um método ligado,
`__main__.C()` para um construtor, que no valor de classe é a classe do
momento, e `__main__.outer.<locals>.inner()`. O traceback mostra só o
quadro de quem chama, com a marca `~^^^^^` da chamada, e nenhum quadro do
prelude.

As mensagens ficam num módulo `calls.py` do prelude. O `binding_error` do
item 37, em `class_value.rs`, já escreve parte delas em Rust, e passa a
chamar o `calls.py` num commit anterior, para que o texto fique num lugar
só.

A ligadora serve à chamada pelo nome, ao método, ao `super().__init__` e
a `Base.__init__(self, ...)`. A chamada de um método despacha pela classe
para a ligadora do método que roda, como o `switch_on_class` faz com o
`__init__`, porque o nome e o default de um override podem mudar. A
chamada por valor de classe do item 37, como `cls(**options)` e
`lexer.__class__(**d)`, chama uma função por classe, que liga, cria e
inicializa o objeto, no lugar de repetir cada braço em cada chamada. O
`type[Lexer]` tem centenas de subclasses e nove chamadas assim no
pygments, e o tamanho do módulo do porte é medido depois desse commit.

O porte ainda não compila, e a medida de 2/dez/2026 usou um programa com
uma base, 300 subclasses sem `__init__` e 9 funções que chamam `cls(...)`
com `cls: type[Lexer]`. Com `cls(**d)`, o módulo tem 223.764 bytes. Cada
subclasse custa cerca de 340 bytes, com o construtor e o nome que a
mensagem da chave repetida lê, e o `bind` com o `calls.py` custa cerca de
78 KB uma vez só. Com `cls(1, b=k)`, os braços de cada chamada dão
159.289 bytes, e a ligação em tempo de execução daria 217.846 bytes. Por
isso a chamada sem `*xs` e sem `**d` continua com um braço por classe e
a ligação conhecida. A função por classe serve à chamada com `*xs` ou
`**d` e ao `__init__` com `*args` ou `**kwargs`, e uma função por classe
base faz o `switch` uma vez, para todas as chamadas.

Um builtin do CPython escrito no prelude tem outras mensagens, como
`sorted expected 1 argument, got 0`. Um `*xs` ou um `**d` numa chamada de
um desses builtins fica recusado, menos o `print(*xs)`, que não tem como
falhar na ligação.

Um `*t` de tamanho conhecido também passa pela ligadora. O `call_bindings`
dá só o primeiro parâmetro de um argumento com `*`, e a ligação na
compilação pediria uma mudança no fork sem ganho para o pygments.

#### O override com default

O `check_override` recusa hoje um override quando o método dele ou o da
base tem default, e quando os nomes, as `Rep` ou o resultado mudam,
porque a chamada pelo slot liga os argumentos pela assinatura da base e
completa os defaults com os globais dela. O CPython toma o default do
método que roda. O pygments tem os dois casos, o `get_style_defs(self,
arg='')` do `LatexFormatter`, com o mesmo default da base, e o
`get_tokens_unprocessed` do `ExtendedRegexLexer`, que acrescenta
`context=None` e muda o tipo de `text`.

A chamada de um método que omite um parâmetro com default, ou que passa
um argumento pelo nome, passa a despachar pela classe para a ligadora do
método que roda, a da seção anterior, quando uma classe abaixo sobrescreve
o método e um dos dois tem default. A ligadora usa os nomes e os defaults
do método que roda, como o CPython. A chamada com todos os argumentos
posicionais continua pelo slot, e o braço do slot completa com os
defaults do override os parâmetros que ele acrescenta. O `check_override`
passa a aceitar um override com defaults e com parâmetros a mais que têm
default, depois dos da base, quando os parâmetros da base mantêm o nome,
o tipo e a `Rep`. O `classmethod` com default continua recusado.

#### O default num `def` interno e num `lambda`

O default de uma função do módulo é um global, avaliado uma vez no
`def`. O de um `def` interno e o de um `lambda` são avaliados cada vez
que o `def` ou o `lambda` roda, no quadro de fora, e um erro num default
mostra a linha do `def` com a marca sob o default. Cada valor da função
tem então os seus defaults, e um default mutável, como `acc=[]`, é
compartilhado só entre as chamadas do mesmo valor.

O `ty` dá a `lambda x, k=2: x * k` o tipo `(x: int, k: int = 2) -> int`,
e um `Callable` sem o `k` aceita esse valor. O `Shape::Callable` do fork
perde hoje a marca do default, e passa a guardar quantos parâmetros do
fim têm default. O tipo de função do compilador ganha esse número. Um
valor de um tipo com `n` defaults é um struct não final, subtipo do
closure do tipo, com um campo por default, do último parâmetro para o
primeiro, e as capturas vêm depois, no struct final. Assim o tipo com
dois defaults é subtipo do tipo com um, e o índice de cada captura
cresce em `n`. O grupo de tipos do emissor põe esses structs entre os
tipos de função e os closures.

A chamada de um `def` interno pelo nome, que hoje é um `CallValue` sem
argumento nomeado, passa a usar o `call_bindings` quando o `ty` dá a
função do `def`, com os argumentos em variáveis escondidas quando a
ordem muda. Um parâmetro sem argumento lê o campo do default no valor. O
`adapt_func` aceita um tipo com menos parâmetros quando os que faltam têm
default no tipo de origem, e a adaptadora lê os campos. O valor de uma
função do módulo com defaults é montado uma vez, num global preguiçoso
pelo `define_lazy_global`, depois que o `def` atribui os defaults, e
assim `f is f` continua `True`.

O marcador de ausente do `Protocol` com `__call__`, na seção do item 41,
sai, porque o valor de um tipo com default já traz o default. O método
ligado com default continua recusado pelo `check_bound`.

O `func_eq` do item 43 só abre o método ligado, e uma adaptadora dá hoje
`h == f` igual a `False` onde o CPython dá `True`. Um commit próprio faz
o `func_eq` abrir a adaptadora pela captura 0.

#### A cópia por forma da chamada

É o desenho da seção "Funções com `*args`", mais estreito. `compile` e
`compile_tests` passam a receber `Options`, com `copy_varargs` ligado por
padrão, e a CLI passa o padrão. Um commit faz as sondas e o corpus
rodarem nos dois modos.

A cópia vale só para uma função do módulo ou do prelude cujo `*args: T`
tem a `Rep::Uniform`, e só quando a forma da chamada muda a `Rep` de
algum argumento. Um `*args: str` já tem a tupla sem caixa, e o
`bygroups` do pygments, com cerca de 2120 chamadas de 1 a 15 argumentos,
faria centenas de cópias. O método fica sem cópia, porque cada override
pediria um slot por forma, e a função dentro de outra também.

Na cópia, um `for` direto sobre `args` vira um bloco por item, quando o
alvo é um nome simples, não é atribuído no corpo, não é capturado e não é
lido depois do `for`. O corpo é baixado uma vez por item, com o
`substituting`, que troca a leitura do nome pelo item guardado com a sua
`Rep`. O `break` sai do bloco de todos os itens, o `continue` sai do
bloco do item, e o `else` roda depois do último. Qualquer outro uso de
`args` lê uma `Tuple[T]` montada uma vez na entrada, o que mantém a
identidade e limita as cópias a uma por forma. A cópia entra no cache
antes do corpo, como no `prelude_copy`, para que a recursão a ache, e não
traz o doctest da função. A chave do `prelude_funcs` ganha as `Rep` dos
itens.

Antes da cópia, um commit mede o tamanho do módulo e o tempo de
compilação do porte do pygments e do corpus, e a cópia entra se o `print`
pedir, pela medida da seção seguinte.

A medida de 2/dez/2026, antes e depois da cópia, deu os mesmos tamanhos.
O módulo do nível 0 tem 25.768 bytes, e os 76 programas do corpus somam
1.963.293 bytes e compilam em 4,5 a 5,0 s. Nenhum deles chama uma função
com `*args` de `object` antes de o `print` ir para o prelude, e o porte
do pygments ainda não compila. A cópia faz um item `None` passar como
uniforme, porque o `None` não tem valor do wasm num parâmetro.

#### O `print` do prelude

O primeiro commit do item mede o `print` de hoje, com 10^7 linhas de um
`int`, um `float`, uma `str` e um objeto com `__str__` para `/dev/null`,
com o laço numa função chamada várias vezes, no deno, como as medidas da
seção "O item 22". Com 10^6 linhas, a mesma medida variava 30% de uma
rodada para outra. Ele mede também o tamanho do módulo e o tempo de
compilação de um programa do nível 0 e do corpus. Os testes ignorados de
`compiler/tests/run/measure.rs` fazem as medidas.

A medida de 2/dez/2026, no deno 2.9.6 com o V8 15.0, deu estes tempos
por linha. Cada número é o menor de cinco processos, menos o menor de
cinco processos que não imprimem nada. Cada faixa vem de três rodadas,
e a variação chega a 15% nas linhas mais curtas.

| linha | ns por linha |
|---|---:|
| `print(i)` | 73 a 80 |
| `print(i + 0.5)` | 264 a 283 |
| `print("x")` | 18 a 21 |
| `print(p)`, com um `__str__` que devolve `"p"` | 17 a 22 |
| `print("x", i)` | 87 a 98 |

O módulo de um programa do nível 0 com um `def` e um `print` de três
valores tem 25.768 bytes e compila em 2,3 ms. Os 76 programas do corpus
que o compilador cobre somam 1.963.022 bytes e compilam em 5,0 a 5,9 s,
sem o tempo do checker, mas com o das consultas de tipo que a compilação
faz ao ty.

O `print` vai para o prelude com a assinatura do typeshed:

```python
def print(*values: object, sep: str | None = " ", end: str | None = "\n",
          file: None = None, flush: bool = False) -> None:
```

O `file` só aceita `None`, porque não há outro destino. Para cada valor,
o `print` escreve o `sep`, converte o valor e escreve a parte, nessa
ordem, porque um `__str__` pode escrever também. Uma intrínseca `write`
genérica baixa para o `reprs.write` da `Rep`, sem montar a `str` de um
número, e cada parte termina num `end_write`, como o `write` do arquivo
do CPython. Num terminal, cada parte que tem `\n` esvazia a saída, como
hoje. Uma intrínseca `flush` chama o `Host::flush`. As duas lançam o
`OSError` do `host.error`, como o `Emitter::print` faz hoje.

O `class_conversion`, o `list_repr_func`, o `str_classes_in` e a recusa
de uma função entre os argumentos continuam no lugar da chamada, porque
dentro do `print` sem cópia o valor é só `Uniform`. O doctest passa a
chamar uma função `write_line(s: str)` do prelude, e o `Expr::Print` e o
`Emitter::print` saem. O traceback de um `__str__` que lança mostra o
quadro de quem chama e o do `__str__`, sem o do `print`.

O portão é a medida de antes. Com a cópia, `print("x", n)` fica a 5% do
tempo de hoje, e o módulo do nível 0 fica a 10% do tamanho. Sem a cópia,
os números ficam no plano, com o do `print(*xs)`.

A medida de 2/dez/2026, com o `print` no prelude e a cópia, deu 77 ns
por linha para `print(i)`, 278 para `print(i + 0.5)`, 21 para
`print("x")` e para `print(p)`, e 98 para `print("x", i)`, todos nas
faixas de antes. O módulo do nível 0 tem 27.047 bytes, 5% mais, e os 76
programas do corpus somam 1.991.492 bytes, 1,4% mais. A cópia do `print`
não tem a classe da tupla de `values`, que o módulo ganha só quando um
`for` sobre ela volta ao laço comum ou quando o código lê a tupla de
outro jeito. Uma chamada com mais de 1000 argumentos usa o `print` sem
cópia, porque uma função do wasm tem no máximo 1000 parâmetros.

#### Fora do item

- Os decoradores de função, que o pygments não usa e que pedem uma
  mudança no `function_info` do fork. Eles entram no item 44a, logo
  depois deste, com a sonda `decorator_func`, como o usuário decidiu em
  2/dez/2026.
- O `/` num `lambda`, e uma função com `*args` ou `**kwargs` como valor,
  que fica recusada no `value_of`, no `rep_of` e no `inner_def`. O
  `Shape::Callable` do fork não guarda o tipo do parâmetro.
- O argumento nomeado numa chamada pelo protocolo, que o item 41 deixou
  para este item, e a chamada de um builtin por um valor de classe, como
  `t = type(x)` e `t("3")`, que o item 43 deixou. O pygments não usa
  nenhum dos dois.
- O `print` com `file=` diferente de `None`, o `print` como valor e um
  `**d` numa chamada de `print`.

#### Os testes

Com o CPython como oráculo, nos dois modos da cópia:

- o `/` com argumento posicional, e o nome de um só posicional passado
  com nome para um `**kwargs`;
- o `*args`, o `**kwargs` e o só nomeado, vazios, com um e com vários
  argumentos de `int`, de `str` e de `object`, numa função, num método,
  num `__init__` e numa função do prelude, e a ordem das chaves;
- a ordem de avaliação de argumentos com efeito, com `f(a=g(), extra=h(),
  b=k())`, `f(k=p(1), *[p(2)])`, `f(*xs, k=xs.append(2))` e um `*xs` de
  um iterador do programa;
- `f(*xs)` com lista e tupla, `f(1, *xs, 3)`, `f(**d)`, `f(*xs, **d)`,
  `cls(**options)`, `lexer.__class__(**d)`, `super().__init__(A, B,
  **options)` e `Base.__init__(self, **options)`, e cada mensagem da
  ligação, cada par de erros que competem, com o nome qualificado e o
  traceback de uma chamada em várias linhas;
- o override com o mesmo default da base, com outro default e com um
  parâmetro a mais com default, chamado por um valor da base com e sem o
  argumento, pela posição e pelo nome;
- o default num `def` interno e num `lambda`, avaliado a cada `def`, com
  um default mutável, um erro num default, o valor com default num
  `Callable` com menos parâmetros, e o argumento nomeado de um `def`
  interno;
- o `print` com `sep`, `end`, `None` nos dois, `flush`, `print()`, um
  `print(*xs)` vazio, um `__str__` que lança no meio, um `__str__` que
  escreve, e `print("a", end="")` seguido de um erro, com a saída e o
  erro juntos, num terminal e num pipe.

As sondas `call_star`, `kwargs`, `l0_print_end`, `lambda_default_full`,
`lambda_default_in_call`, `lambda_noarg_default`, `nested_def_default`,
`print_end`, `print_flush`, `print_sep`, `print_sep_end`, `print_star`,
`star_args` e `star_print` passam de `Unsupported` para o que o CPython
dá. `print_func` e `decorator_func` ficam.

#### Os commits

1. `compiler: measure the time of print`, com o programa, o tamanho e o
   tempo de compilação, e os números no plano.
2. `compiler: give params_of every parameter in the order of the
   checker`, sem mudar o que o compilador aceita.
3. `compiler: lower a def with positional-only parameters`
4. `compiler: lower a def with *args`, nos três caminhos.
5. `compiler: lower a def with **kwargs`, com as variáveis escondidas.
6. `compiler: write the messages of an argument binding in calls.py`,
   com o `binding_error` do item 37.
7. `compiler: bind a call with *xs or **d at run time`, para a função
   chamada pelo nome.
8. `compiler: bind a call of a method with *xs or **d at run time`, com
   o `super` e o `Base.__init__`.
9. `compiler: bind a call of a class value at run time`, com a função
   por classe e a medida do porte.
10. `compiler: accept an override of a method with defaults`, com o
    despacho pela classe da chamada que omite um default.
11. No fork do `ty`, o `Shape::Callable` com o número de defaults, e
    aqui o `cargo update -p ty_python_semantic`.
12. `compiler: lower a default of a def inside a function and of a
    lambda`, com a chamada pelo nome.
13. `compiler: adapt a function value with defaults to fewer
    parameters`, com o global preguiçoso da função do módulo.
14. `compiler: compare an adapter by the function it wraps in func_eq`
15. `compiler: take Options in compile and compile_tests`
16. `compiler: run the probes and the corpus with and without copies`
17. `compiler: copy a function with *args for the shape of a call`, com
    a medida antes.
18. `compiler: lower a for over *args once per item in a copy`
19. `compiler: add the write and flush intrinsics`
20. `compiler: move print to the prelude`, com `sep`, `end`, `file` e
    `flush`, sem o `Expr::Print`.

### O item 46

O item troca a exceção do runtime, um `$Exc` com um `$Class` da tabela
de `cpython/exception.rs`, por um objeto de uma classe do prelude. O
programa não ganha sintaxe nova, e o portão é o traceback e o relatório
dos doctests iguais, byte a byte, aos de hoje. O pygments usa o item
por baixo de tudo da 7h, nas suas cinco classes de exceção, como
`ClassNotFound(ValueError)`, e nos 147 `raise`.

#### As classes do prelude

Um módulo novo do prelude, `exceptions.py`, define as classes. A raiz é
`Raisable`, uma classe escondida com o campo `args: tuple[object,
...]`. `BaseException(Raisable)` vem em seguida, e depois a hierarquia
inteira de `Class::of`, cada classe com a sua base e o corpo `pass`.
`IOError` e `EnvironmentError` são nomes de `OSError`, e a ligação dos
nomes dos builtins os leva a ela. A classe `spython(Raisable)` toma o
lugar de `Class::Limit`. Ela fica fora de `BaseException`, e assim o
`except:` do item 47, que testa `BaseException`, não a captura. O
programa não vê o nome dela, e o módulo `spython` que ele importa não a
encontra.

O `New` de uma classe que descende de `Raisable` preenche `args` com os
argumentos posicionais, como o `BaseException_new` do CPython, e as
classes do prelude não têm `__init__`. Assim a criação de uma exceção do
prelude é um `struct.new`, sem a ligação do `*args`, e o item 47 só
acrescenta o `__init__` do aluno.

`Raisable.__str__` cobre, neste item, só o que os lançamentos de hoje
criam. Sem argumento, o `str` é vazio, e com um argumento, que é sempre
um `str`, é o próprio argumento, pela intrínseca `as_str`. O `str` de um
argumento de outro tipo e o da tupla de vários argumentos trazem o `str`
e o `repr` de todo valor uniforme, e ficam para o item 47, junto com o
`__repr__`. O `KeyError` guarda, como hoje, o `repr` da chave feito no
`raise`. Guardar a própria chave passa o `repr` para a hora de escrever
o traceback, onde um `__repr__` que escreve ou que lança muda a saída, e
isso entra no item 47 com o `<exception str() failed>`.

Cada classe de `exceptions.py` é uma cópia, e o `type_name` de uma
cópia põe o nome em minúsculas, como faz de `List` o `list`. As cópias
de `exceptions.py` guardam o nome declarado, e um teste confere o nome
de cada classe.

O teste de `cpython/exception.rs`, que compara a base e a última linha
de cada classe com as do CPython, passa a ler as classes do
`exceptions.py`.

#### O traceback no objeto

O traceback não é um campo do Python. O layout acrescenta um campo
mutável `(ref null $Frame)` ao struct de toda classe que descende de
`Raisable`, depois do id e da identidade, como faz com o
`IDENTITY_FIELD`. O `$Frame` fica fora do grupo recursivo, como hoje.
Nenhuma `Rep` nova entra, e o prelude não lê o campo.

#### A última linha do traceback

`exceptions.py` define `last_line(e: Raisable) -> str`, com o
`type_name(e)` e o `str(e)`, e só o nome quando o `str` é vazio. O
escritor do traceback de uma exceção que nada captura escreve os
quadros como hoje e chama `last_line` para a última linha. O `caught`
dos doctests guarda o resultado de `last_line` com o `\n`, e reconhece o
`spython` pelo id da classe, e não mais por um `ref.eq` com o global da
classe.

#### O lançamento

A tag continua uma só. A carga passa a ser um `(ref struct)`, porque o
emissor cria a tag e lança exceções antes do grupo recursivo das
classes, como o estouro do `i31` e a divisão do `IntRepr`. O emissor
faz `ref.cast` para o struct de `Raisable` onde lê ou grava o traceback.

O emissor lança, sem passar pela lowering, as classes de cada
`Message` de `cpython/mod.rs` e de cada `Class` que fica na IR, como o
`TypeError` e o `spython` do `Expr::Expect`, o `AttributeError` do
`NotNone` e o `NameError` e o `UnboundLocalError` de uma leitura. O
enum `Class` passa a ser exatamente essa lista. Para cada classe dela,
a lowering monta uma função da IR, `new_C(text: str | None) ->
Raisable`, que cria `C()` ou `C(text)`, e o `Program` leva as funções
pela classe. Assim o emissor nunca pede uma classe sem função. Essas
classes contam sempre como instanciadas. O emissor reserva uma função
`raise_C` por classe e a define em `finish`, como faz hoje com `text`,
porque ele lança antes de conhecer os índices das funções do programa.
O erro de WASI escolhe a sua classe por uma cadeia de testes sobre o
errno, agora com as funções `raise_C`.

As funções `new_C`, `last_line` e os métodos de `exceptions.py` não têm
sítio nem o teste de profundidade. Sem isso, o `RecursionError` lançado
no limite passaria de novo pelo teste e não terminaria.

Ficam em Rust o `Message`, o `last_line` e o `OS_ERRORS`, porque o
`trap.rs` escreve o traceback de um `MemoryError` e de um
`RecursionError` depois que o wasmtime para, e o `flush` final que
falha escreve a sua linha sem lançar.

A IR troca `Stmt::Raise { class, arg, site }` por `Stmt::Raise { value,
site }`, em que `value` é a criação do objeto. Os 16 sítios da lowering
que lançam uma classe dos builtins chamam uma função só, que cria o
objeto com o argumento.

#### Fora do item

- `try` e `except`, a classe de exceção do aluno com uma base do
  prelude, o `raise` de um objeto e o `__init__` do aluno, no item 47.
- O `str` de um argumento que não é `str` e o de vários argumentos, o
  `__repr__`, a chave do `KeyError` guardada como valor e o
  `<exception str() failed>`, no item 47.
- O nome qualificado, no item 40, e o módulo, como `m.Erro: x`, no
  item 54.
- `__cause__`, `__context__` e `__suppress_context__`, no item 49.
- Os campos próprios de algumas classes do CPython, como o `errno` do
  `OSError`, o `value` do `StopIteration` e o `name` do `NameError`.

#### As medidas

O primeiro commit mede o tamanho do nível 0 e do corpus, e o tempo de
um doctest cujos exemplos lançam. O programa do nível 0 de hoje já
escreve um `float`, e por isso o commit acrescenta um programa que
escreve só um `int` e um que não escreve nada. Todo programa chama o
`print`, e assim as classes de `OS_ERRORS` e o `spython` entram em todo
programa. Esse é o custo esperado, no lugar dos dois structs e do
global de cada classe de hoje. O portão é o nível 0 com até 5% a mais,
nos três programas, e o corpus com até 3% a mais. Fora disso, o item
volta ao usuário antes do commit da troca da carga.

#### Os testes

Os testes de traceback e de doctest de hoje são o portão, sem mudança,
inclusive o doctest que chega ao limite do `spython`. Entram testes
novos para:

- o lançamento de cada classe da lista pelo runtime, com o nome que a
  última linha escreve;
- o `OSError` de uma saída que falha, com uma subclasse;
- o `KeyError` de `dict.py`, de `set.py` e de `format.py`, com chave
  `str`, `int` e tupla, `raise KeyError()` e `raise KeyError(None)`;
- `raise IOError("x")` e `raise EnvironmentError("x")`;
- o `RecursionError` de uma recursão dentro de um `__repr__`;
- um doctest que espera um `KeyError`.

#### Os commits

1. `compiler: measure level 0 programs that print an int or nothing`,
   com o doctest cujos exemplos lançam.
2. `compiler: add exceptions.py to the prelude`, com o teste da
   hierarquia e dos nomes contra o CPython, sem uso ainda.
3. `compiler: add a new_C function for each class the emitter raises`,
   só na lowering, sem chamada ainda. O portão de tamanho roda aqui.
4. `compiler: carry a Raisable object in the exception tag`, com o
   campo do traceback no layout, as funções `raise_C`, e `last_line`
   no traceback e nos doctests. O `Stmt::Raise` fica como está e chama
   a `new_C` da classe.
5. `compiler: lower a raise to an object of the prelude`, com o
   `Stmt::Raise { value, site }`.
6. `compiler: remove the exception structs of the emitter`, com o
   `$Exc`, o `$Class` e o `class_global`.

### O item 47

O item traz a exceção como valor, a classe de exceção do aluno, o
`raise` de um objeto e o `try` com `except`, `except E as e`, `except
(A, B)`, `except:` e `else`. O `finally` e o `with` ficam para o item
48, e o `__context__`, o `from` e o `StopIteration` para o 49. O
pygments usa o `try` em 78 lugares, quase todos `except E:` ou `except E
as e:` com um corpo curto.

O item tem duas partes, cada uma com a sua revisão e o seu portão. A
47a traz a exceção como valor e a classe do aluno, e se testa sem `try`,
pelo traceback de uma exceção que nada captura, pelo `print(e)` e pelo
`isinstance`. A 47b traz o `try`. Os riscos das duas são diferentes, a
47a no modelo de objeto e no tamanho, a 47b no fluxo de controle.

#### A exceção como valor

Hoje uma classe de exceção dos builtins só aparece num `raise`. O
`rep_of` de `builtins.ValueError` não acha classe nenhuma, e o
`isinstance` e o `type[E]` a recusam. A 47a dá ao tipo de cada classe
dos builtins que `exceptions.py` define o `Rep::Object` da cópia dela,
pelo mesmo `prelude_class_of` que o `raise` usa. Assim `e =
ValueError("x")`, um parâmetro `e: Exception`, uma lista de exceções, o
`isinstance(e, LookupError)` e o `print(e)` funcionam sem `try`, como no
CPython. `IOError` e `EnvironmentError` chegam a `OSError` pela ligação
dos nomes dos builtins de hoje.

A criação de um objeto de uma classe que descende de `Raisable` monta a
tupla dos argumentos posicionais da chamada e a guarda em `args`, como o
`BaseException_new` do CPython. A tupla sai do sítio da chamada, no
`construct_object`, e não da função que cria o objeto, porque essa
função recebe os argumentos já ligados ao `__init__`, e `F(1).args`,
`F(a=1).args` e `F(1, b=3).args` dão `(1,)`, `()` e `(1,)` com `def
__init__(self, a, b=2)`. O mesmo vale para a chamada de um `cls:
type[E]` e para `E(*xs)`.

`Raisable` ganha `__init__(self, *args: object)`, que guarda `args`,
como o `BaseException_init`, para o `super().__init__(...)` da classe do
aluno. A criação chama o `__init__` só quando o mais próximo não é o de
`Raisable`, porque o dele guarda a mesma tupla que a criação já guardou.
Assim a criação de uma exceção do prelude continua um `struct.new`, e a
`new_C` do emissor não muda. A verificação dos campos sem valor continua
dispensando só o `args`, e só numa classe que descende de `Raisable`,
agora também numa classe do programa.

O `OSError` com dois a cinco argumentos cria no CPython uma subclasse
pelo errno, com o texto `[Errno 2] x`, e fica recusado. Os argumentos
nomeados das classes do prelude, como o `name=` do `NameError`, também
ficam recusados.

`Raisable.__str__` e `__repr__` ficam como os do CPython. O `str` é
vazio sem argumento, o `str` do argumento com um, e o `str` da tupla com
mais de um. O `repr` é o nome com o `repr` do argumento entre parênteses
com um, e o nome com o `repr` da tupla nos outros casos. O `str` e o
`repr` de um `object` saem do `UniformStr` e do `UniformRepr`. `KeyError`
passa a guardar a própria chave, e o `KeyError.__str__` dá o `repr` dela
com um argumento, como o `KeyError_str`. O `__repr__` próprio do
`KeyError` sai, e o `raise` deixa de fazer o `repr` da chave.

O `last_line` chama o `str(e)` de todo programa, e assim o `UniformStr`
entra em todo programa, e o `UniformRepr` em todo programa que lê um
`dict`. O portão de tamanho roda nesses commits.

Até a 47b, um `__str__` ou um `__repr__` que lança enquanto o traceback
é escrito sai do escritor sem tratamento. Os testes da 47a deixam esse
caso para o commit do `<exception str() failed>`.

#### O objeto da classe

As classes de `exceptions.py` ganham o objeto da classe, que o `type(e)`,
o `type(e).__name__`, o `issubclass` e o `class_value_call` do item 37
usam. O `builtin_object` e o `builtin_named` mandam todo nome que
`exceptions.py` define para o objeto da cópia, e assim `type(e) is
ValueError` compara dois objetos iguais. O módulo do objeto é
`builtins`, e o `repr(ValueError)` dá `<class 'ValueError'>`. O global de
cada objeto é preguiçoso, como o do `builtin_object`, e o `switch` sobre
a classe de um `type[Exception]` só tem braços para as classes que o
programa cria. Sem isso, as 20 classes que o emissor lança fariam
crescer todo `type(x)` sobre um `object`.

O `raise` aceita qualquer valor cujo rep descende de `Raisable`, uma
classe de exceção com qualquer argumento posicional e um valor `type[E]`,
que ele chama sem argumentos. Um `raise E` cuja classe pede argumentos
no `__init__` fica recusado, porque o CPython lança ali um `TypeError`.

#### A classe do aluno

`program_base` acha hoje a base só entre as classes do programa, e
`class E(ValueError)` cai na recusa das classes que não são dataclass
nem `Enum`. A 47a aceita como base uma classe de `exceptions.py`, pela
cópia dela. A classe do aluno tem campos, métodos, `__init__`,
`super().__init__(...)` e `__str__` como qualquer classe. O layout
numera os ids em pré-ordem a partir das raízes, com as cópias entre
elas, e assim uma classe do programa sob uma cópia cai no intervalo da
cópia, e o `except ValueError` e o `isinstance` a reconhecem pelo mesmo
teste de intervalo. O `has_traceback` dá a ela o campo do traceback pela
raiz. Uma dataclass e um `Enum` com base de exceção ficam recusados,
porque o `__init__` gerado não preenche `args` como o CPython e o caso
não aparece no pygments.

O `join` de dois reps de objeto passa a dar o ancestral comum mais
próximo, e não só a classe de um deles. Sem isso, `ValueError |
TypeError` vira `Uniform`, e o `e.args` de um `except (ValueError,
TypeError) as e` cai na leitura de atributo de uma união.

#### O `try`

A IR ganha `Stmt::Try { body, handlers, else_ }`, e cada handler tem as
classes, o lugar do `as` e o corpo. O lugar é um local na função e um
global no módulo. A classe de um `except` é um nome de classe, inclusive
`IOError` e `EnvironmentError`, ou uma tupla de nomes, e outra expressão
fica recusada. Uma classe que `exceptions.py` não define, como
`SystemExit` e `KeyboardInterrupt`, fica recusada, e o item 48 traz o
`SystemExit` com o `exit()`. Um `except E` antes do `class E` dar o
`NameError` de hoje, pelo teste do `Binding::Class`. O `except:` testa
`BaseException`, e assim a classe `spython` dos limites continua fora do
alcance dele.

Os percursos que hoje ignoram o `try` ganham o caso dele, no commit que
o traz. São o `Bindings::add` do `flow.rs`, que declara as variáveis, o
`capture::Walk`, que acha as closures e as variáveis capturadas, o
`always_returns`, em que o `try` retorna quando o corpo ou o `else`
retornam e todo handler retorna, o `init.rs`, que acompanha os campos do
`__init__`, o visitante da IR e o `spread.rs`. O tipo do nome do `as`
sai do `HasType` do handler, que o fork já tem.

O emissor faz do `try` um `try_table` que captura só a tag das
exceções, nunca com `catch_all`, que no V8 pegaria também o estouro da
pilha. Na captura, numa função que tem quadro, o quadro da função entra
no traceback com o sítio do local `site`, como o `PyTraceBack_Here` do
CPython. O handler guarda a exceção capturada num local escondido, testa
as classes de cada `except` em ordem pelo teste de intervalo dos ids,
liga o nome do `as` e roda o corpo. O `else` roda quando o corpo termina
sem exceção, fora do `try_table`.

O nome do `as` fica sem valor em toda saída do handler, como o `finally:
del e` implícito do CPython. Isso vale para o fim do corpo, para um
`break`, um `continue` e um `return`, e para uma exceção que sai do
handler, que um `try_table` do próprio handler captura para apagar o
nome e relançar. Uma leitura depois dá o `NameError` no módulo e o
`UnboundLocalError` na função, pelas flags de definição de hoje, com
três ajustes. O `define_global` passa a ter uma contagem que desce e uma
ordem que nunca se repete. O `first_bindings` das classes deixa de
contar como ligado um nome que um `except ... as` do módulo liga. E uma
closure que captura o nome do `as` o recebe numa célula, porque o
`capture.rs` conta a ligação e a remoção como duas.

Um `except` que não casa e um `raise` sozinho relançam a exceção do
local escondido, e não a do nome do `as`, que o handler pode ter
trocado. Eles não acrescentam o quadro de novo, porque ele entrou na
captura, e por isso não usam `throw`, que o `try_table` de fora
capturaria como uma exceção nova. Eles saltam, por um `br` com a
exceção, para o primeiro destino que houver entre:

- a entrada sem quadro do `try` mais próximo cujo corpo os contém, na
  mesma função;
- a captura do exemplo, num doctest;
- um bloco depois do `try_table` da função, que só tira 1 do contador de
  profundidade e lança;
- uma entrada do `uncaught` que não acrescenta o quadro, no módulo.

Numa função do prelude sem quadro, o relançamento é um `throw`, porque
ela não tem `try_table` nem contador. O `raise` sozinho entra só dentro
de um `except` da mesma função, e um `def` ou um `lambda` dentro do
handler não conta. Fora disso ele fica recusado até o item 49, que traz
o global da exceção tratada. Um `raise e` lança como hoje, o quadro
entra de novo, e o traceback guardado cresce a cada `raise e`, como no
CPython. Uma exceção que uma função chamada no handler lança passa pela
captura comum e ganha o quadro, também como no CPython.

O contador de profundidade já volta ao valor certo na captura, porque o
`reraise` de cada função desenrolada tira 1. A pilha do `DuringRepr` não
volta. O `try` e o `begin_example` guardam o topo dela na entrada e o
restauram na captura, e sem isso um `__repr__` que lança e é capturado
faria o `repr` seguinte do mesmo objeto escrever `...`.

O `RecursionError` do teste de profundidade é um `throw` comum, e o
`try` o captura sem mudança. O estouro da pilha do wasm e a falta de
memória do wasmtime continuam traps, que nada captura, como hoje.

Um `OSError` de uma escrita pode ser capturado, e o `print` seguinte
encontra o estado da saída do host como a escrita que falhou o deixou.
Um teste compara isso com o CPython.

#### O prelude

- `last_line` escreve `<exception str() failed>` quando o `str(e)`
  lança, com um `except BaseException`, como o `_safe_string` do
  CPython. Uma exceção `spython` dentro do `str` passa pelo `except`, e
  o `uncaught` e o `caught` dos doctests a tratam como a exceção que
  termina o programa.
- O `dict.py` e o `set.py` deixam a estrutura consistente quando um
  `__eq__` ou um `__hash__` lança no meio, porque testam a chave antes de
  escrever. Um laço que insere vários itens para no meio, como no
  CPython. O item só acrescenta testes.
- Os iteradores do `dict` e do `set` já repetem o erro de tamanho depois
  que o tamanho volta, como o `di_used = -1` do CPython. O iterador
  reverso do `dict` repete também o erro de chaves mudadas, e um teste o
  compara com o CPython.
- O `sort.py` esvazia a lista durante a ordenação e a perde se uma
  comparação lança, e o `merge_lo` e o `merge_hi` não devolvem a parte
  que está na área temporária. As duas correções precisam do `finally` e
  ficam para o item 48.

#### Fora do item

- `finally`, `with`, `del`, `exit()` e o `SystemExit`, no item 48.
- `raise ... from ...`, o `__context__` e o `raise` sozinho fora de um
  `except`, no item 49.
- O `raise StopIteration`, o fim do `map` e do `filter` num
  `StopIteration` da função e a PEP 479 da expressão geradora, no item
  49. A expressão geradora que deixa escapar um `StopIteration` escreve
  o traceback dele, a mensagem de causa e o `RuntimeError`, e isso
  precisa do `__cause__`.
- O `__qualname__` na última linha, no item 40, com as classes
  aninhadas, e o módulo no nome, no item 54. O runner dos doctests do
  engine roda o arquivo como `__doctest__` e não põe o módulo do próprio
  arquivo no nome.
- O `except*` e o grupo de exceções, recusados pelo checker na 7k. O
  `add_note` fica de fora, como diz a tabela do que fica de fora.
- Uma classe de `except` que não é um nome nem uma tupla de nomes.
- Uma dataclass ou um `Enum` que descende de uma exceção.
- O `OSError` com mais de um argumento e os argumentos nomeados das
  classes do prelude.
- Os campos próprios de algumas classes do CPython, como o `errno` do
  `OSError` e o `name` do `NameError`, sem item. O `code` do
  `SystemExit` vem no item 48.

#### As medidas

O primeiro commit da 47b acrescenta três medidas de tempo, do programa
compilado no V8 contra o CPython. A primeira roda um laço que chama uma
função dentro de um `try` que não lança, e tem de ficar a até 5% do
mesmo laço sem o `try`. A segunda lança e captura um `ValueError` a
cada volta, de dentro do `try`, de uma e de três chamadas abaixo dele,
e de um `KeyError` do `dict.py`, porque cada função com quadro captura e
lança de novo. A terceira repete a do doctest que lança, do item 46,
porque o `last_line` muda. Um tempo acima de três vezes o do CPython
volta ao usuário.

O portão de tamanho roda nos commits do `str` e do `repr` dos
argumentos, da chave do `KeyError`, do objeto da classe e do `last_line`
com `try`. O limite é o nível 0 com até 3% a mais nos três programas e
o corpus com até 1% a mais. Fora disso, o item volta ao usuário antes do
commit.

#### Os testes

Cada commit tira de `EXPECTED` em `probes.rs` os probes que passa a
cobrir, porque o teste dos probes confere o resultado exato. A 47a cobre
`raise_user_l2`, `raise_user_l4`, `exception_class_l2_raise`,
`user_exception_uncaught` e `exc_subclass_init`. A 47b cobre `try_basic`,
`try_as`, `try_bare_except`, `try_exception_base`, `try_tuple`,
`except_name_l5_print`, `keyerror_str`, `recursion_caught`,
`user_exception`, `user_exception_fields`, `exc_class_attr` e
`raise_reraise`. O `exc_note` passa a dizer 7k. Entram testes novos
para:

- `raise ValueError` sem chamada, `raise cls` com um `type[E]` do
  prelude e do programa, e uma exceção criada numa função e lançada
  noutra;
- `e: Exception` como parâmetro, uma lista de exceções, `type(e) is
  KeyError` e `type(e).__name__`;
- o `args` de `E(x=1)`, de `E(1, b=3)` e de um `super().__init__` com
  outro argumento;
- o `str` e o `repr` de uma exceção sem argumento, com um e com vários,
  inclusive o `KeyError` com chave `str`, `int` e tupla;
- a classe do aluno com campos e `__str__`;
- o `except` de cada forma, com `IOError` numa tupla, a ordem dos
  handlers, o `else`, uma exceção no `else` e um `except` que não casa;
- o `except Exception`, o `except BaseException` e o `except:` sobre um
  limite do `spython`, que eles não capturam;
- o traceback de uma exceção relançada com `raise` sozinho e com `raise
  e`, na função, no módulo e num doctest, um `raise` sozinho depois de um
  `try` interno dentro do handler, e um no corpo de um `try` interno;
- o nome do `as` lido depois do handler, no módulo, na função e numa
  closure, depois do fim, de um `break`, de um `continue`, de um `return`
  e de uma exceção que sai do handler;
- uma tupla nova devolvida de dentro do `try` e de um handler;
- o `__repr__` que lança dentro do `repr` de uma lista, capturado num
  `try` e num doctest, e o `repr` seguinte;
- o `<exception str() failed>`;
- o `RecursionError` capturado no limite, com o número da profundidade
  escrito, e a recursão de novo depois dele, no wasmtime e no deno;
- o `RuntimeError` de um `dict` e de um `set` que mudam de tamanho num
  `for`, capturado, com o erro repetido depois que o tamanho volta;
- o `except` de um erro do runtime, como o `ZeroDivisionError`, um
  `print` depois de um `except OSError` e um doctest que captura uma
  exceção.

#### Os commits

47a:

1. `compiler: give a builtin exception class the Rep of its copy`, com
   o `isinstance` e o parâmetro anotado.
2. `compiler: join two object reps to their nearest common class`.
3. `compiler: create a prelude exception with any positional argument`,
   com a tupla montada no sítio da chamada.
4. `compiler: write the str and repr of every argument of Raisable`.
5. `compiler: keep the key of a KeyError as its argument`.
6. `compiler: give the classes of exceptions.py a class object`, com o
   `type(e)` e a chamada de um `type[E]`.
7. `compiler: raise an exception object or a class value`.
8. `compiler: add the __init__ of Raisable for super().__init__`.
9. `compiler: accept a program class with a base of exceptions.py`.

47b:

10. `compiler: measure the time of try and of a caught raise`.
11. `compiler: lower try with except and else`, com os percursos, o
    quadro na captura, o local escondido, o relançamento sem quadro de
    um `except` que não casa e a pilha do `DuringRepr`.
12. `compiler: unbind the name of an except at each exit`.
13. `compiler: lower a bare raise inside an except`.
14. `compiler: write <exception str() failed> in the last line`.
15. `compiler: test the exceptions of the prelude structures`, com os
    iteradores do `dict` e do `set`.

### O item 48

O item traz o `finally`, o `with`, o `del` de um nome, de um item e de
uma fatia, e o `exit()` e o `quit()` com o `SystemExit`. Ele também
corrige o `sort.py`, que perde os itens da lista quando uma comparação
ou uma `key` lança. O `raise ... from`, o `raise` sozinho fora de um
`except` e o `StopIteration` ficam para o item 49. O `__context__` e a
mensagem de encadeamento do traceback já vieram no item 47. A
referência é o CPython 3.13, que não avisa de um `return` dentro de um
`finally`. O 3.14 avisa, pela PEP 765, e o checker não acompanha esse
aviso.

#### O `finally`

A IR ganha `Stmt::Finally { body, cleanup }`. Um `try` com `except` e
`finally` vira um `Stmt::Finally` cujo corpo é o `Stmt::Try` de hoje, e
assim uma exceção de um handler ou do `else` passa pelo `cleanup`, como
no CPython.

O emissor faz uma cópia só do `cleanup`. O CPython copia o corpo do
`finally` em cada saída, e assim um `finally` dentro de um `finally`
cresce como o produto das saídas dos dois. Com uma cópia só, o tamanho
cresce como a soma. O emissor abre um bloco para o `cleanup` e, dentro
dele, um `try_table` para o corpo. Cada saída do corpo guarda o seu
número num local escondido, o `which`, e salta para o fim do bloco. As
saídas são:

- o fim do corpo, com o número 0;
- uma exceção, que o `try_table` captura num local, com o número 1;
- um `return` que sai do corpo;
- um `break` ou um `continue` de um laço de fora do corpo.

Depois do `cleanup`, o emissor testa o `which` contra cada saída que o
corpo usou, numa sequência de `if`. Ele conhece as saídas só depois do
corpo, e por isso não usa um `br_table`, que pediria os blocos antes. O
fim do corpo segue depois do último `if`. A exceção é relançada sem
quadro novo, pelo mesmo `reraise` do `except` que não casa. O `return`, o
`break` e o `continue` rodam as saídas de fora do `finally` e saltam
para o seu destino, como fazem hoje.

O caminho da exceção testa antes a classe `spython` dos limites, como o
`except:` faz, e relança um limite sem rodar o `cleanup`. Um limite
termina o programa, e um `return` no `cleanup` não pode descartá-lo nem
seguir com um valor errado. Assim um `with` também não chama o
`__exit__` num limite.

O `Exit` do emissor ganha o caso `Finally`, com o local `which` e a
lista das saídas que o corpo já usou. O `run_exits` e o
`leave_loop_body` param no primeiro `Finally`. Eles guardam o número da
saída no `which` e saltam para o `cleanup`, que roda o resto das saídas
de fora depois dele. Assim um `return` dentro de dois `finally` roda os
dois, do mais interno para o mais externo. Um `break` de um laço que
está dentro do corpo do `finally` não passa por ele, pelo `around` que o
`leave_loop_body` já compara.

O valor de um `return` é calculado antes do `cleanup`, como no CPython,
e vai para um local da função, o local da saída. O valor fica na pilha
quando nenhum `Finally` está entre o `return` e a função, como hoje. Um
`return` que devolve uma tupla por valor, pelo `spread` do item 22, usa
um local por campo. O `return` final, depois do último `cleanup`, lê o
local da saída, chama o `leave` do contador de profundidade numa função
com quadro, como hoje, e retorna. Assim um `cleanup` que lança não tira
1 do contador duas vezes.

Um `return`, um `break` ou um `continue` dentro do `cleanup` trocam a
saída guardada e descartam a exceção, como no CPython 3.13. Eles são
saídas comuns do `cleanup`, que não está entre os `Exit` enquanto roda.

O `cleanup` roda como um handler quando a saída é uma exceção. Antes de
saltar, o caminho da exceção põe a exceção no global da exceção tratada
e restaura o topo da pilha do `DuringRepr`, como a captura do `except`.
Uma exceção nova no `cleanup` tem então a do corpo como `__context__`. O
`cleanup` fica dentro de um `Exit::Handled` com a exceção tratada da
entrada do `try`, que cada saída do `cleanup` devolve. No fim do corpo,
o global já tem esse valor, e a devolução não muda nada.

O `raise` sozinho dentro de um `finally` fica recusado até o item 49. A
lowering do `cleanup` guarda e zera a contagem de handlers, como faz o
`def`, e assim um `raise` sozinho num `finally` dentro de um `except` cai
na recusa, em vez de relançar a exceção do `except` de fora.

O `Stmt::Bound` e o `Exit::Handled` do item 47 continuam como saídas
copiadas em cada saída, e não viram um `Stmt::Finally`. Eles têm duas ou
três instruções sem chamada, que nunca lançam e nunca saem, e uma cópia
custa menos que o `which` e a sequência de `if`. Essa é a resposta ao
achado 14 do `/simplify` da 47b.

Os percursos da AST já descem no `finalbody`, mas dois partem do estado
errado. O `capture::Walk` percorre o `finalbody` com as variáveis
atribuídas no fim do corpo, e o corpo pode lançar antes de qualquer
atribuição. Ele passa a percorrê-lo com as atribuídas na entrada do
`try`, e depois do `try` o conjunto é o das saídas mais o que o
`finalbody` atribui. O `init.rs` trata hoje o `try` com `finally` pelo
braço geral, que dá o `self` como escapado. Ele passa a ler o
`finalbody` com os campos atribuídos na entrada, e depois do `try` os
campos são os de depois do `try` mais os que o `finalbody` atribui. O
`always_returns` já está certo. Na IR, o visitante, o `spread.rs`, o
`any_stmt` e o `unbinds_ordered` do emissor ganham o `Stmt::Finally`.

#### O `with`

O `with` vira IR que já existe, sem um nó novo, como a expansão da PEP
343:

```python
manager = EXPR
value = manager.__enter__()
hit = False
try:
    TARGET = value
    SUITE
except BaseException as e:
    hit = True
    if not manager.__exit__(type(e), e, traceback):
        raise
finally:
    if not hit:
        manager.__exit__(None, None, None)
```

`manager` e `hit` são locais escondidos. O `__enter__` e o `__exit__`
são os métodos da classe do aluno pelo `call_special`, e outro valor
fica recusado. O `raise` é o `Stmt::Reraise`, que não acrescenta o
quadro de novo. O resultado do `__exit__` passa pelo teste de verdade de
hoje, e um `__exit__` anotado com `-> None` nunca suprime a exceção. A
chamada do `__exit__` tem o sítio da expressão do contexto, e o quadro
dela no traceback aponta para a linha dessa expressão, como no CPython,
também na forma entre parênteses em várias linhas.

A expansão tem dois `try_table` e duas chamadas do `__exit__`. Um
`Finally` só, cujo `cleanup` lesse o caminho da exceção, teria um de
cada, mas pediria um nó novo ou uma expressão que lesse o `which`. O
commit do `with` mede o tamanho de um `with`, e o nó novo fica para
quando a medida pedir.

O terceiro argumento do `__exit__` é o traceback. O spython não tem o
módulo `types`, e o aluno anota o parâmetro com `object`. O
`exceptions.py` ganha uma classe escondida `traceback`, sem campos, cujo
objeto o `with` cria na captura. O `repr` dela é o
`<traceback object at 0x...>` do CPython, pelo `UniformRepr` do item 38.
O primeiro e o segundo parâmetros aceitam `object`, `type[BaseException]
| None` e `BaseException | None`, pela coerção comum dos argumentos.

`with a, b:` e a forma entre parênteses encaixam um `with` no outro,
como no CPython. O alvo do `as` é qualquer alvo de uma atribuição. O
`async with` fica recusado, como hoje.

Os percursos da AST não têm hoje o caso do `with`. O `Bindings::add`
passa a declarar o alvo do `as` e a descer no corpo, o `capture::Walk` e
o `init.rs` descem no corpo, e o `always_returns` conta o corpo de um
`with` cujo `__exit__` é anotado com `-> None`, como o ty. Sem isso, o
alvo não vira variável e `def f() -> int: with C(): return 1` fica
recusado.

A recusa do `yield` dentro de um `try` com `finally`, que a seção dos
geradores prevê, vale para a IR depois da expansão, e assim pega também
o `with`.

#### O `del`

`del x` lê a flag de definição da variável e lança o `NameError` ou o
`UnboundLocalError` de hoje quando ela não tem valor. Depois ele tira o
valor, pelo `unbind` do item 47, que a IR expõe como `Stmt::Unbind`. A
variável precisa da flag, e o nome entra no mesmo conjunto dos nomes que
um `except ... as` desliga. Um commit antes renomeia esse conjunto para
`unbound` no `capture.rs`, no escopo e no `vars.rs`. Assim uma closure
recebe numa célula uma variável que um `del` desliga, e o
`first_bindings` das classes não conta como ligado um nome do módulo
que um `del` desliga. O `Bindings::add` conta o `del x` como uma ligação
de `x`, como o CPython, que faz de `x` uma variável local da função. Um
`del` de um nome de `global` desliga o global, e o `unbinds_ordered`
passa a ver o `Stmt::Unbind` de um global ordenado. Um `del` de um nome
`nonlocal` desliga a célula, e a leitura na closure dá o `cannot access
free variable` que o `name_error.rs` já escreve.

Toda leitura de uma variável que um `del` desliga testa a flag, também
num laço. O custo é o mesmo do nome de um `except ... as`, e o item o
aceita.

O `del` de um campo e o de um item de um objeto do aluno com
`__delitem__` vieram no item 38. O commit dos itens estende o
`delete_item` ao `List` e ao `Dict`. `del xs[i]`, `del d[k]`, `del
xs[a:b]` e `del xs[a:b:c]` chamam o `__delitem__` do `List` e do `Dict`
e as funções `del_slice` e `del_slice_step` do `list.py`, como o
`xs[a:b] = ys` chama o `set_slice`. As mensagens são as do CPython,
`list assignment index out of range` e o `KeyError` com a chave. O
`del` de uma fatia com passo anda como o `list_ass_subscript` do
CPython. O `del obj[a:b]` de um objeto do aluno continua recusado,
porque o compilador não tem objeto `slice`. Um alvo entre parênteses ou
entre colchetes desliga cada alvo, em ordem. O `del` de um item de uma
tupla, de uma `str` e de um `set` fica com o erro do checker. O `del`
de um nome de classe ou de função e o `del` no corpo de uma classe ficam
recusados.

#### O `SystemExit`, o `exit()` e o `quit()`

O `exceptions.py` ganha `SystemExit(BaseException)`, com o campo `code`
que o `__init__` preenche como o `SystemExit_init` do CPython. O `code`
é `None` sem argumento, o argumento com um e a tupla `args` com mais de
um. A criação do `SystemExit` passa pelo caminho com `__init__` do item
47, porque o `__init__` mais próximo não é o de `Raisable`.

`exit` e `quit` são funções do prelude, `def exit(code: object = None)
-> NoReturn`, que lançam `SystemExit(code)`, como o `Quitter.__call__`
do CPython. Assim `exit()` dá `SystemExit(None)`, com `args == (None,)`,
e um doctest escreve `SystemExit: None`. Por serem funções, `exit` cabe
numa expressão, num `lambda` e como valor, e um `def exit` do aluno a
esconde pelo caminho comum dos nomes. O `NoReturn` faz o
`always_returns` contar uma chamada de `exit` como o fim do corpo. O
`Quitter` também fecha o stdin, e o compilador não lê o stdin até a
fatia 10, que traz o `input()` e esse fechamento.

O `except Exception` não captura o `SystemExit`, e o `except:`, o
`except BaseException` e o `finally` capturam.

O `uncaught` testa a classe antes do traceback, mas só num programa que
cria um `SystemExit`, como o `switch` sobre as classes do item 47. Um
`SystemExit` chama a função `exit_code(e)` do prelude, que devolve o
código e o texto. Com um `code` `None`, o código é 0 e o texto é vazio.
Com um `int`, o código é o `int` módulo 256, que é o que o Linux faz com
ele, e o `int` de 31 bits cabe sempre no `int` do C. Com outro valor, o
código é 1 e o texto é o `str` dele com um `\n`. O runtime escreve o
texto no stderr, pelo envoltório do `safe_last_line`, e chama o
`add_exit` com o código, que esvazia o stdout. Um `str` que lança
escreve só o `\n`, como o `_Py_HandleSystemExit`, que limpa o erro. O
`Exceptions::exit` não serve, porque reduz o código a 0 ou 1.

O wasmtime recusa no `proc_exit` um código de 126 para cima, com o erro
`exit with invalid exit status outside of [0..126)`, e o deno aceita
qualquer código. O módulo passa ao `proc_exit` o código do CPython em
todo host, porque o deno é o alvo. O wasmtime só roda os testes, e
neles um código de 126 para cima compara com o CPython só no deno. No
wasmtime, o teste confere o erro do host. A divergência fica restrita
ao wasmtime.

Um doctest captura o `SystemExit` de um exemplo como qualquer exceção,
porque o `doctest` do CPython o captura com um `except:`. Um `exit()` no
corpo do módulo de um arquivo com doctests termina antes dos testes, e o
teste compara a mensagem de `RAISED_BEFORE_TESTS` com o engine.

#### O `sort.py`

O `sort` e o `sort_key` esvaziam a lista durante a ordenação. Com o
item, um `try` com `except BaseException` e `raise` devolve os itens à
lista quando a ordenação lança, sem o erro de lista mudada, como o
`list_sort_impl` do CPython, que só o lança quando a ordenação termina
bem. O `else` faz o `give_back` de hoje. Uma `key` que acrescenta à
lista e depois lança perde o que acrescentou, como no CPython.

O `sort_items` e o `sort_items_key` desfazem num `finally` a inversão do
`reverse=True`, como o `fail:` do `list_sort_impl`, que inverte de volta
antes de devolver os itens.

O `merge_lo` e o `merge_hi` devolvem à lista, num `finally`, a parte que
está na área temporária, como o `Fail` e o `Succeed` do CPython, com as
chaves e, quando há, os valores. A cauda `elif na > 0` do fim normal sai
para o `finally`, e o ramo `copy_b` deixa `na = 0`, porque a cópia nos
dois lugares escreveria os itens duas vezes. Assim a lista que volta
depois de uma comparação que lança tem cada item uma vez, na ordem em
que a ordenação os deixou.

Se a medida do `sort` passar de 3%, o plano B guarda `dest`, `pa` e
`na` em campos do `Sort` e põe o `finally` no `merge_at`, fora do laço
quente.

#### As medidas

O primeiro commit acrescenta ao `measure.rs` uma medida do `sort`, que
precisa do tempo de antes. Ela ordena um milhão de itens, de `int`, de
`str`, de objetos com um `__lt__` do aluno e com `key=`, pelo `shortest`
de várias rodadas, e roda antes e depois dos commits do `sort.py`. O
tempo depois tem de ficar a até 3% do tempo antes.

O commit do `finally` acrescenta ao `measure_try` um laço que chama uma
função dentro de um `try` com `finally` que não lança, e um laço que faz
um `return` de dentro de um `finally`. Os dois têm de ficar a até 5% do
mesmo laço sem o `try`. Fora desses limites, o item volta ao usuário.

O portão de tamanho roda nos commits do `finally`, do `sort.py`, do
`with` e do `SystemExit`. O limite é o nível 0 com até 1% a mais nos
três programas e o corpus com até 1% a mais.

#### Os testes

Cada commit tira de `EXPECTED` os probes que passa a cobrir. Entram
testes novos para:

- o `finally` no fim do corpo, numa exceção que nada captura, numa
  exceção que um `except` captura, num `except` que não casa e numa
  exceção de um handler e do `else`;
- o `return`, o `break` e o `continue` de dentro do corpo, de dentro de
  um handler e de dentro do `else`, com o `finally` rodando uma vez;
- o `return` de uma tupla por valor de dentro de um `finally`;
- um `return`, um `break` e um `continue` de dentro do `cleanup`, que
  descartam a exceção, e um `return 1` no corpo com um `return 2` no
  `cleanup`;
- um laço com `break` próprio dentro do `cleanup`, e um `break` de um
  laço interno dentro do corpo do `finally`;
- dois `finally` encaixados com um `return` de dentro dos dois, um
  `finally` dentro de um `cleanup`, e um `break` num `finally` dentro de
  um `except ... as e` num laço, com o `cleanup` lendo `e`;
- uma exceção no `cleanup`, com a do corpo como `__context__` no
  traceback;
- o `RecursionError` que passa por um `finally`, com a recursão de novo
  depois dele;
- um limite do `spython` dentro de um `finally` e de um `with`, que não
  roda o `cleanup` nem o `__exit__`;
- a recusa de um `raise` sozinho num `finally` dentro de um `except`;
- o `with` com uma classe do aluno, com `as` e sem, com uma tupla no
  alvo, com várias expressões e entre parênteses em várias linhas, um
  `__exit__` que suprime, um que não suprime, um que lança, um
  `__enter__` que lança, o segundo `__enter__` de `with a, b` que lança,
  um `return`, um `break` e um `continue` de dentro do corpo, e um
  `exit()` dentro do corpo;
- os parâmetros do `__exit__` com cada anotação, um `__exit__` com
  `-> bool`, e o `repr` e o `type(tb).__name__` do terceiro argumento;
- o `del` de um nome no módulo, numa função, de um parâmetro, de um
  global, de um `nonlocal` e de uma variável capturada, com a leitura
  depois, o `del` de um nome sem valor, e `del a, b`, `del (a, b)` e
  `del [a, b]`;
- o `del` de um item de lista, de um item de `dict` com chave ausente,
  de uma fatia e de uma fatia com passo, com índice negativo e fora do
  intervalo, e `del self.campo[i]`;
- `exit()`, `exit(None)`, `exit(0)`, `exit(3)`, `exit(True)`,
  `exit("msg")`, `exit` com um objeto cujo `__str__` lança, `raise
  SystemExit(1, 2)`, `quit()`, `a or exit()`, o `SystemExit` capturado
  com o `code`, um `except Exception` que não o captura, um `finally` que
  roda antes do fim, um `exit()` num doctest, um antes dos doctests e um
  no nível 0;
- os códigos 126 e 255 e `exit(-1)`, comparados com o CPython no deno
  e com o erro do host no wasmtime;
- a lista depois de uma comparação que lança e de uma `key` que lança,
  com `sort`, `sort(reverse=True)` e `sort(key=..., reverse=True)`, numa
  lista que chega ao `merge_lo`, ao `merge_hi` e ao `count_run`,
  comparada com a do CPython.

#### Os commits

1. `compiler: measure the time of a sort`.
2. `compiler: rename the names that an except unbinds to unbound`.
3. `compiler: lower del of a name`, com o `Stmt::Unbind`. Probe
   `del_name`.
4. `compiler: lower del of a list item, a dict item and a slice`.
   Probes `del_list_item`, `del_dict_item`, `del_slice` e `delitem`.
5. `compiler: lower try with finally`, com o fim do corpo, a exceção,
   o limite, os percursos e a medida. Probe `try_else_finally`.
6. `compiler: run the finally at a return from its body`, com o local
   da saída. Probe `finally_return`.
7. `compiler: keep a returned tuple in one exit local per field`.
8. `compiler: run the finally at a break and a continue`. Probe
   `finally_break`.
9. `compiler: let a return in a finally drop the exception`.
10. `compiler: give back the items of a list when a sort raises`, com a
    inversão do `reverse=True`.
11. `compiler: give back the temporary area of merge_lo and merge_hi`.
12. `compiler: add a hidden traceback class to exceptions.py`.
13. `compiler: lower with`. Probes `with_class` e `with_multi`.
14. `compiler: add SystemExit and end the program at an uncaught one`.
15. `compiler: add exit and quit to the prelude`. Probes
    `exit_builtin`, `exit_code_str`, `exit_l0_print`, `l0_exit` e
    `systemexit_code`.

### O item 49

O item traz o `raise ... from ...`, o `from None`, a mensagem de causa do
traceback, a leitura e a escrita de `__cause__`, `__context__` e
`__suppress_context__`, e o `raise` sozinho fora de um `except`. Ele
também deixa o aluno lançar o `StopIteration`. O `map` e o `filter`
terminam num `StopIteration` da função, e a expressão geradora que um
consumidor recebe troca o `StopIteration` do corpo pelo `RuntimeError` da
PEP 479. A referência é o CPython 3.13.

O pygments usa pouco do item. Ele tem um `raise ValueError(...) from err`
no `lexer.py` e três `raise StopIteration` no lexer do robotframework,
que um `except StopIteration` da mesma classe captura. Ele não usa o
`from None`, os atributos nem a PEP 479, e os seis `raise` sozinhos dele
estão dentro de um `except`.

A recusa do `raise StopIteration` de hoje olha só a classe escrita no
`raise`. Um `raise e` com `e: Exception`, um valor de `type[Exception]` e
um `raise` sozinho dentro de um `except StopIteration` já lançam um
`StopIteration`, e o compilador aceita hoje programas que divergem do
CPython num `map` ou numa expressão geradora. O item fecha esse buraco,
e os testes dos commits do `map` e da expressão geradora usam esses
caminhos antes que a recusa saia.

#### A causa e o cabeçalho

O cabeçalho de uma exceção ganha dois campos depois da dica, a causa, um
`(ref null struct)`, e a flag de supressão do contexto, um `i32`. Assim
o lugar da dica não muda. Os dois campos só entram num programa com a
marca da seção "O traceback com a causa". Em toda exceção, eles
deixariam o nível 0 que não imprime nada 2% maior e o corpus 1,1%
maior. O `header` do `repr`, que é o único lugar que
cria um cabeçalho, os cria nulo e 0, e o `Raisable` do runtime ganha o
lugar dos dois. O prelude não os vê, como o traceback, o contexto e a
dica.

A IR ganha `Stmt::SetLink { exception, link, value }` e
`Expr::Link { exception, link }`, com `Link` igual a `Cause`, `Context`
ou `Suppress`. Escrever a causa põe também 1 na flag, como o
`PyException_SetCause` do CPython. O `value` da causa e do contexto tem a
`Rep::ObjectOrNone` de `BaseException`, e a leitura do campo faz um
`ref.cast` nulo para o struct de `BaseException`. O `value` da flag tem a
`Rep::Bool`.

#### O `raise ... from ...`

O `do_raise` do CPython avalia `X`, depois `Y`, depois cria `X` se é uma
classe e depois cria `Y` se é uma classe. Assim `raise E from g()` chama
`g` antes do `__init__` de `E`. O `raise` de hoje cria o objeto de uma
classe na hora em que avalia o operando, e por isso um commit antes
separa as duas fases numa função que serve aos dois operandos. A
primeira fase avalia o operando e guarda num local escondido o valor de
classe ou o objeto. A segunda cria o objeto de um valor de classe, pelos
caminhos de hoje, o `raise_object`, o `exception_without_args` e o
`switch_on_class_as`. O `raise` sem `from` chama as duas fases em
seguida e não muda.

Um `None` literal dá a causa nula, e um valor de `BaseException | None`
passa como está. Uma causa cuja rep não converte para a
`Rep::ObjectOrNone` de `BaseException`, como uma união de duas classes
com a `Rep::Uniform`, fica recusada. O objeto de `X` recebe a causa por
um `Stmt::SetLink` e segue para o `Stmt::Raise`, que põe o contexto.
Assim `raise X from None` deixa a causa nula e a flag em 1, e o
traceback não mostra o contexto.

#### O traceback com a causa

Hoje o `uncaught` percorre só o contexto. Com o item, cada elo segue a
regra do `TracebackException` do CPython 3.13 com `compact=True`. A
causa vem primeiro, se não é nula e ainda não está na cadeia, com a
mensagem `The above exception was the direct cause of the following
exception:`. Senão vem o contexto, se a flag é 0, se ele não é nulo e
se ainda não está na cadeia, com a mensagem de hoje. Uma causa que já
está na cadeia cai assim para o contexto quando a flag é 0, como no
CPython. A mensagem depois de um elo é a da causa quando a exceção do
elo é a causa da exceção do elo seguinte. Um elo que entrou como
contexto não pode ser essa causa, porque a causa vem antes e já estaria
na cadeia.

O teste de que uma exceção já está na cadeia percorre a lista da cadeia
com `ref.eq`. Sem ele, `raise e from e` escreveria o traceback de `e`
sem fim, e o CPython o escreve uma vez. A cadeia é curta, e o custo
quadrático não pesa.

O CPython só escreve `Traceback (most recent call last):` para uma
exceção que tem traceback. Uma causa ou um contexto que nunca foi
lançado, como o `KeyError("k")` de `raise ValueError from KeyError("k")`,
aparece só com a última linha. O laço pula o cabeçalho e os quadros
quando o campo do traceback é nulo.

A leitura da causa e da flag, o teste da cadeia e o cabeçalho pulado só
entram num programa que tem um `from`, uma escrita de um dos três
atributos ou uma expressão geradora consumida. A lowering marca isso,
como marca a criação de um `SystemExit` no item 48, e o `Raisable` do
runtime leva a marca. Os outros programas guardam o laço de hoje, que lê
só o contexto. Ele não precisa do teste, porque o `raise` corta o ciclo
do contexto e o `raise` sozinho não muda o contexto, e todo elo dele foi
lançado.

#### O ciclo pelo contexto

Um ciclo pelo contexto fica possível quando o aluno escreve
`__context__`. O `raise` do runtime passa então a parar o percurso da
cadeia num ciclo que já existia, pelo algoritmo de Floyd do
`_PyErr_SetObject`, que anda um segundo ponteiro na metade da velocidade.
Sem isso, o `raise` de outra exceção dentro de um handler cuja exceção
está no ciclo ficaria preso. O algoritmo só entra num programa que
escreve `__context__`, por uma segunda marca, e uma expressão geradora
não paga por ele.

#### Os atributos

A leitura e a escrita de `__cause__`, `__context__` e
`__suppress_context__` de um objeto cuja classe descende de
`BaseException` viram o `Expr::Link` e o `Stmt::SetLink`, no caminho do
atributo da lowering, ao lado da leitura de um campo. Uma `property` no
prelude passaria pelo caminho geral, mas o `is_special` dá esses nomes
como especiais, o `push_method` recusa um método especial decorado e o
`plain_form` de uma classe do prelude pararia o compilador num `expect`.
Mudar esses guardas para três nomes custa mais que o caso no caminho do
atributo. O objeto pode ter a rep de uma classe só, como o `e` de
`except (A, B) as e`, que tem a classe comum das duas. Uma rep sem
classe fica recusada.

Escrever `__suppress_context__` aceita só um `bool`, como o `ty`, e o
`TypeError` do CPython para outro valor não aparece. O `__traceback__`,
o `with_traceback` e o `add_note` ficam de fora. O `__traceback__`
pediria o mesmo objeto de traceback a cada leitura, e o `traceback`
escondido do item 48 cria um novo a cada `with`.

#### O `raise` sozinho

Fora de um handler, o `raise` sozinho vira `Stmt::RaiseHandled`, que lê
o global da exceção tratada. Com o global nulo, ele lança `RuntimeError:
No active exception to reraise` no sítio do `raise`. Senão, ele relança
a exceção sem quadro novo, como o `Stmt::Reraise`. Assim o `raise` numa
função que um `except` chama relança a exceção do `except`, e as
chamadas acrescentam os seus quadros no caminho, como no CPython, que
não acrescenta o quadro do `raise` sozinho.

Dentro de um handler, o `Stmt::Reraise` de hoje continua, porque o local
da exceção capturada é o mesmo valor do global e dispensa o teste. O
`finally` do item 48 zera a contagem de handlers no `cleanup` e assim
passa ao `Stmt::RaiseHandled`. No caminho da exceção, o `cleanup` já põe
a exceção no global, e o `raise` a relança. No fim normal do corpo, o
global é o do `try` de fora, e o `raise` relança essa exceção ou lança o
`RuntimeError`, como no CPython. O `__exit__` de um `with` que recebe uma
exceção roda dentro do handler da expansão, e um `raise` sozinho nele
relança a exceção.

#### O `StopIteration`

A lowering deixa de recusar o `raise` de um `StopIteration`. O
`StopIteration` passa a ser uma exceção como as outras em todo lugar,
menos em dois, o `map` e o `filter`, e a expressão geradora.

No CPython, o `map_next` e o `filter_next` devolvem o `StopIteration` da
função como qualquer erro, e quem o limpa é o consumidor, o `FOR_ITER`,
o `PyIter_Next` e o `next` com default. Todo consumidor de um iterador
do prelude chama o `next()`, e assim limpar no `next()` dá o mesmo
resultado. O `next()` de `Map1` a `Map5`, de `FilterBy` e de
`FilterTrue` põe um `try` em volta da chamada da função e do teste de
verdade, com um `except StopIteration` que devolve `False`. Um método
`step()` separado, com o `try` no `next()` em volta dele, custava 19% no
laço sobre o `map` e sobre o `filter`, e o `try` só em volta da chamada
fica no tempo de antes. O `__next__` público do item 27, que deixa o
`StopIteration` passar com a mensagem da função, separa o passo então.
O `__bool__` do aluno no teste do `filter` roda dentro do `try`, como o
`PyObject_IsTrue` do `filter_next`. O `return` de dentro do `except` restaura o global da
exceção tratada, e uma exceção depois do laço não ganha o
`StopIteration` como contexto. O `map` não termina com isso, e o `for`
seguinte continua do próximo item, como no CPython.

A chamada da função da expressão geradora, em `generator.rs`, fica num
`try` no código em volta, com um handler que troca o `StopIteration` por
um `RuntimeError("generator raised StopIteration")` com ele como causa,
no sítio da chamada. Um `try` dentro da função, em volta do laço, deixava
o laço 16% mais lento no V8, e o `try` em volta da chamada roda uma vez
por chamada. O `Stmt::Try` ganha a forma sem quadro, cujo `catch` não
acrescenta o quadro do código em volta, porque o traceback do
`StopIteration` termina em `<genexpr>`. Uma outra exceção ganha esse
quadro no `raise` sozinho do handler. O prelude não cria exceções, e
assim o `RuntimeError` sai da lowering, com o `new_C` da classe e o
`Stmt::SetLink` da causa. O teste de verdade de `any` e de `all` roda no
consumidor no CPython, mas não lança nada aqui, porque a lowering recusa
o `any` e o `all` de uma expressão geradora de objetos. O `fsum_add` não
chama código do aluno. O primeiro iterável roda fora da função, como no
CPython, e um `StopIteration` dele passa sem troca. É o traceback do
CPython:

```
Traceback (most recent call last):
  File "g.py", line 7, in <genexpr>
    print(sum(f(x) for x in [1, 2, 3]))
              ~^^^
  File "g.py", line 3, in f
    raise StopIteration
StopIteration

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "g.py", line 7, in <module>
    print(sum(f(x) for x in [1, 2, 3]))
          ~~~^^^^^^^^^^^^^^^^^^^^^^^^^
RuntimeError: generator raised StopIteration
```

Uma compreensão de lista não é um gerador e deixa o `StopIteration`
passar, como no CPython. Uma compreensão dentro de uma expressão
geradora está no corpo dela, e o `StopIteration` vira o `RuntimeError`.
O `StopIteration` de um `map` dentro de uma expressão geradora termina o
`map` antes de chegar ao corpo dela.

#### Fora do item

- O `next()` sem default, que relança o `StopIteration` do `map` com o
  passo separado do `next()`, no item 27, e o iterador do aluno, com o `__next__` que
  lança `StopIteration`, no item 50. A sonda `user_iter` fica para o
  item 50.
- O `value` do `StopIteration`, que o `ty` dá como `Any`, e as funções
  com `yield`.
- O `__traceback__`, o `with_traceback` e o `add_note`.

#### As medidas

O primeiro commit acrescenta ao `measure.rs` três medidas, pelo
`shortest` de várias rodadas e descontada a rodada vazia, como no
`measure_print`. A primeira é um laço sobre um `map` e um sobre um
`filter` de dez milhões de itens. A segunda é `sum` sobre uma expressão
geradora de dez milhões de itens. A terceira é um milhão de chamadas de
`sum` sobre uma expressão geradora de três itens, onde pesa o custo do
`try` em volta de cada chamada. Cada uma tem de ficar a até 3% do tempo
antes do commit que a afeta. O `measure_try` roda de novo nos commits 4
e 7, porque os campos novos, a causa e o algoritmo de Floyd mudam o
caminho de todo `raise`.

O portão de tamanho roda nos commits 4, 5, 6, 7, 9 e 10. O limite é
o nível 0 com até 1% a mais nos três programas e o corpus com até 1% a
mais. O commit 5 mede também um programa que lê os atributos de várias
classes de exceção. Fora de um desses limites, de tempo ou de tamanho,
o item volta ao usuário.

#### Os testes

Cada commit tira de `EXPECTED` as sondas que passa a cobrir. Entram
testes novos, comparados com o CPython, para:

- `raise X from e` num `except`, `raise X from None`, `raise X from
  ValueError`, `raise ValueError from KeyError("k")`, que escreve a
  causa sem o cabeçalho do traceback, uma causa de uma variável
  `BaseException | None` com e sem valor, uma causa de um valor de
  `type[Exception]`, a recusa de uma causa de uma união, e a ordem de
  `raise E from g()` e de `raise h()() from g()` com um `__init__` que
  escreve;
- `raise e from e`, uma causa cuja causa é a exceção lançada, uma causa
  que já está na cadeia com a flag em 0, e uma causa com contexto
  próprio, com o traceback de cada um;
- a leitura dos três atributos antes de um `raise`, depois de um
  `raise` num `except`, depois de um `from` e de um `from None`, e num
  `except (A, B) as e`;
- `e.__cause__ = None`, que põe a flag, `e.__cause__ = outra`,
  `__suppress_context__ = False` depois de um `from None`, e
  `__context__` escrito à mão, que aparece sem o cabeçalho do traceback;
- um ciclo de dois pelo contexto na cadeia da exceção tratada, que um
  `raise` dentro do handler atravessa sem travar, no commit 7;
- o `raise` sozinho numa função que um `except` chama, com o traceback
  sem o quadro dela, no corpo de um `try` dessa função com um `except`
  local, num `finally` com exceção e sem, num `finally` dentro de um
  `except`, num `__exit__` com exceção e sem, num exemplo de doctest, e
  sem exceção tratada, no módulo e numa função;
- `raise StopIteration` e `raise StopIteration("fim")` sem captura,
  capturado por `except StopIteration` e por `except Exception`, uma
  subclasse `class Fim(StopIteration)` do aluno, e os três caminhos que
  já passavam pela recusa;
- `list(map(f, xs))`, `sum(map(f, xs))`, `a, b = map(f, xs)`, `zip` e
  `enumerate` sobre um `map` que termina cedo, `for` sobre `map` e sobre
  `filter` com uma função que lança `StopIteration`, um segundo `for`
  sobre o mesmo `map`, o padrão do robotframework, com um `raise
  StopIteration` que a própria função do `map` captura, um `__bool__`
  que lança no `filter(None, xs)` e no resultado da função de um
  `filter`, e uma exceção depois do laço sem o `StopIteration` como
  contexto;
- `sum`, `any`, `all`, `min`, `max`, `sorted`, `list` e `"".join` sobre
  uma expressão geradora cujo corpo lança `StopIteration`, o
  `RuntimeError` com `__context__ is __cause__` e a flag em `True`, um
  `__bool__` que lança no `any` e no `all`, uma `key` de `min` que
  lança, um `StopIteration` do primeiro iterável, uma compreensão de
  lista sozinha e uma dentro de uma expressão geradora, uma expressão
  geradora dentro de outra, e um `map` dentro de uma expressão geradora;
- um doctest cujo exemplo lança com `from`, que escreve só a última
  linha.

#### Os commits

1. `compiler: measure the time of map, filter and a generator`.
2. `compiler: split the raised object out of raise`, com as duas fases.
3. `compiler: raise the class that a call gives`, porque o `raise g()`
   com `g` que devolve uma classe era recusado.
4. `compiler: lower raise from`, com os dois campos sob a marca, a causa
   no traceback, o teste da cadeia e o cabeçalho pulado. Sonda
   `raise_from`. A mensagem entre dois elos sai da causa do elo seguinte,
   e o elo da cadeia não ganha campo.
5. `compiler: read __cause__, __context__ and __suppress_context__`.
6. `compiler: write __cause__ and __suppress_context__`.
7. `compiler: write __context__ with the cycle check of CPython`.
8. `compiler: lower a bare raise outside a handler`.
9. `compiler: end map and filter at a StopIteration of the function`.
10. `compiler: raise RuntimeError at a StopIteration of a generator`,
    com a forma sem quadro do `Stmt::Try`, que só o handler da PEP 479
    usa.
11. `compiler: allow a raise of StopIteration`, com os testes do 9 e do
    10.

O commit 11 vem por último porque, antes do 9 e do 10, um
`StopIteration` do aluno daria um resultado diferente do CPython num
`map`, num `filter` e numa expressão geradora.

### Os itens 27 e 50

O item 27 traz o `iter()` e o `next()` explícitos sobre os iteradores do
prelude, e o item 50 traz o `__iter__` e o `__next__` do aluno e os
métodos especiais num `Protocol`. Os dois têm um plano só, por decisão do
usuário em 5/dez/2026, porque o `__next__` público do prelude serve aos
dois. Os commits do item 27 vêm primeiro. A referência é o CPython 3.13.

O usuário decidiu quatro pontos em 5/dez/2026:

1. O `for` sobre uma classe que só tem `__getitem__`, o protocolo antigo
   de sequência, fica de fora.
2. Todo método especial entra num `Protocol`, e não só `__iter__` e
   `__next__`.
3. O protocolo como união fechada entra neste item, como base dos
   métodos especiais.
4. Uma operação sobre um valor de `Protocol` é uma função gerada no fim,
   pelo mecanismo das funções estruturais, com um braço por classe, por
   cópia do prelude e por tipo escalar que satisfaz o protocolo.

O pygments usa o item assim. A classe `Lookahead` do lexer de SQL guarda
`iter(x)` num campo, com `x: Iterable[str]`, e o `__next__` dela chama
`next(self.iter)` e deixa o `StopIteration` passar. A `_TokenType` tem
`__iter__ -> Iterator[str]`, que devolve `iter(self.parts)`. O
`do_insertions` do `lexer.py` chama `next(insertions)` dentro de um
`try` com `except StopIteration`. O `__iter__` da `Style` é um gerador e
fica com as funções com `yield`.

#### O `__next__` e o `next_or` do prelude

A base `Iter[T]` ganha dois métodos públicos. O `__next__` chama o
`next()` e lança `StopIteration()` no fim. O `next_or[D](d: D) -> T | D`
devolve `d` no fim, como o `get_or` do `Dict`. O `next(it)` sobre um
iterador do prelude chama o `__next__`, e o `next(it, d)` chama o
`next_or` com o tipo do default. Um método do prelude só entra no módulo
quando uma chamada o alcança, e por isso um programa sem `next` não muda.

O `next()` de um iterador que embrulha outro, como `enumerate`, `map`,
`filter` e `zip`, termina num `StopIteration` de dentro, que o `for`
limpa. O `next(it)` do CPython deixa esse `StopIteration` passar com a
mensagem dele:

```python
def f(x: int) -> int:
    raise StopIteration("m")

next(enumerate(map(f, [1])))    # StopIteration: m
```

Por isso cada classe que embrulha outro iterador ganha um `__next__`
próprio, que chama o `__next__` do iterador de dentro e segue a função C
do CPython. O `enum_next`, o `map_next` e o `filter_next` deixam o
`StopIteration` passar. O `__next__` de `Map1` a `Map5`, de `FilterBy` e
de `FilterTrue` chama a função e o teste de verdade sem o `try` do
`next()`, porque um `__bool__` do aluno também pode lançar o
`StopIteration`. O `zip_next` sem `strict` deixa passar. Com `strict`,
ele limpa o `StopIteration` antes de olhar os outros argumentos, e o
`ValueError` sai sem contexto, com "longer" quando um argumento seguinte
ainda tem item e "shorter" quando um argumento depois do primeiro acaba
antes. O `__next__` do `zip` com `strict` limpa o `StopIteration` por um
`return` de dentro do `except`, como o `next()` do `map`, e lança o
`ValueError` depois do `try`. O `has_next` ganha uma variante sobre o
`__next__` para esse caso. Os iteradores do fim da cadeia, como
`ListIter` e `DictKeyIter`, herdam o `__next__` da base.

O `next()` de um iterador sobre um `dict`, sobre um `set` e sobre uma
lista já termina de vez, como pede o item 27, e o item não muda isso. O
`enumerate`, o `map`, o `filter` e o `zip` não terminam de vez, e chamam
o iterador de dentro de novo a cada `next()`, como o CPython.

O `plain_form` recusa hoje todo método especial fora do
`COMPILED_SPECIAL`, inclusive no prelude. O commit 1 deixa o prelude
declarar o `__next__`. A classe do aluno só o ganha no commit 4, que põe
`__iter__` e `__next__` no `COMPILED_SPECIAL`, com um braço próprio no
`check_special` para a forma `(self)`.

#### A guarda da PEP 479

O item 49 põe o `try` da PEP 479 em volta da expressão geradora só num
programa em que o texto `StopIteration` aparece. Com o item 27, o
`StopIteration` sai também do `next(it)` sem default. O teste de hoje
procura um trecho do texto, e o trecho `next` aparece em `node.next` e
em `next_node`. A regra nova olha os nós `Name` do programa e dos
exemplos dos doctests, e liga a guarda quando um deles é o
`StopIteration` ou o builtin `next`. O `__next__` do aluno que termina
lança o `StopIteration` pelo nome ou por um `next()`, e fica coberto pela
mesma regra. A chamada explícita de `it.__next__()` continua recusada. A
compreensão de lista não é um gerador e não ganha a guarda.

#### O `iter()` e o `next()` sobre um valor uniforme

O typeshed dá `Iterator[T]` ao `iter()` de uma lista, de um `dict` e de
um `str`, e por isso `it = iter(xs)` é um valor uniforme do
`Kind::Iterator`, que guarda o próprio `ListIter`. O `iter(it)` de um
iterador devolve o mesmo objeto, e `iter(it) is it` dá `True`.

As funções estruturais ganham três métodos:

- `Method::IterValue`, o `iter()` como valor. O braço de um iterador
  devolve o próprio objeto, e o braço de um iterável devolve o iterador
  novo da classe. O resultado é uniforme, e o do `Method::Iter` é a cópia
  de `Iter` que o `for` e os consumidores pedem.
- `Method::Next`, que chama o `__next__` da classe no braço e converte o
  item para a `Rep` do tipo.
- `Method::NextOr`, que chama o `next_or` com o tipo do default, como o
  `Method::Get` faz com o `get_or`.

O `iter()` e o `next()` sobre um valor de classe conhecida, como `e =
enumerate(xs)`, chamam o método direto, sem função gerada. O `next()`
sobre um `Iterator[T]` uniforme traz o `__next__` de toda classe de
iterador que o programa faz, e o dos iteradores de dentro delas.

#### O `__iter__` e o `__next__` do aluno

A classe do aluno, comum ou dataclass, passa a aceitar `__iter__(self)`
e `__next__(self)`, sem outros parâmetros. O `iter(obj)` chama o
`__iter__` e devolve o que ele devolve, sem adaptador. O `next(obj)`
chama o `__next__`. O `next(obj, d)` chama uma função gerada por classe
e por `Rep` do default, com o `__next__` dentro de um `Stmt::Try` cujo
handler devolve `d` para um `StopIteration` ou uma subclasse dele e
relança o resto. A função mantém o `try` fora do laço de quem chama,
que o item 49 mediu 16% mais lento com um `try` dentro. O handler não
acrescenta quadro e restaura o global da exceção tratada pelo `return`,
então uma exceção depois não ganha o `StopIteration` como contexto.

O `for` e os consumidores pedem um `Iter[T]`. O `iter_from` sobre um
objeto de uma classe com `__iter__` chama o `__iter__` e trata o
resultado por três casos:

- Um objeto de uma classe do aluno com `__next__` vira um `NextIter[T]`,
  uma classe nova de `iterators.py` que guarda o `__next__` ligado como
  um `Callable[[], T]`. O `next()` dela chama a função num `try` com
  `except StopIteration` que devolve `False`, como o `Map1`, e o `return`
  de dentro do `except` restaura o global da exceção tratada. O
  `__next__` dela chama a função sem o `try`. O `NextIter` não guarda o
  fim, porque o `__next__` do aluno pode voltar a dar itens depois de um
  `StopIteration`.
- Um iterador do prelude passa como está.
- Um valor uniforme de `Iterator[T]` passa pela função estrutural do
  `Method::Iter`.

O `NextIter` fica só por dentro do `for` e dos campos de `enumerate`,
`zip`, `map` e `filter`, e o programa nunca o vê. O `iter(obj)` do
programa devolve o objeto do `__iter__`, e `type(iter(obj))` dá a classe
do aluno. O `for` chama o `__iter__` mesmo quando ele devolve `self`,
como o CPython, porque o método pode ter efeito. O `NextIter` fica fora
dos braços das funções estruturais, como o `IterAs` ficou no item 24, e
o comentário de `structural_func` sobre o adaptador muda junto.

O método ligado do item 43, o `bound_method`, parte de um
`ast::ExprAttribute` e recusa os métodos especiais. O commit 5 separa
dele a parte que liga um método pelo slot e pelo nome, sem o nó, e a
deixa ligar o `__next__`.

O `NextIter` custa um `call_ref` por item, e o fim de cada `for` custa um
`raise` que atravessa duas chamadas. A alternativa, um `while` com o
`try` escrito pela lowering em volta da chamada direta do `__next__`,
serve só ao `for` sobre uma classe conhecida. O plano fica com o
adaptador em todo lugar e mede o custo no commit dele, com as medidas da
seção "As medidas".

Com o `iter_from`, o `for`, as compreensões, o desempacotamento,
`list`, `tuple`, `set`, `dict`, `sorted`, `sum`, `min`, `max`, `any`,
`all`, `enumerate`, `zip`, `map`, `filter` e o `join` passam a aceitar
o objeto. O `for_loop` ganha o caminho do iterador para um objeto com
`__iter__`, e o `iterator_item` ganha uma vez o item de uma classe do
aluno, pelo `__next__` dela ou pelo `__next__` do que o `__iter__`
devolve. Ele serve à `Rep` do alvo do `for`, aos consumidores de
`consumer.rs` e de `set.rs`, ao `may_reach` e ao `may_widen`.

O `list`, o `tuple`, o `sorted`, o `[*c]` e o `extend` do CPython chamam
o `__len__` de uma classe que tem `__iter__` e `__len__`, para reservar
o espaço, e um `__len__` que lança ou que devolve um número negativo
muda o resultado. Esses consumidores chamam o `__len__` do aluno antes
do iterador, como o `PyObject_LengthHint`, com o `ValueError:
__len__() should return >= 0`. O `set`, o `sum`, o `enumerate` e as
compreensões não o chamam.

O `in` sobre um objeto sem `__contains__` e com `__iter__` cai no
iterador, como o CPython, e usa o `__contains__` da base `Iter[T]`, que
compara pelo item primeiro. O `in` e o `reversed` sobre uma classe com
`__getitem__` e `__len__`, sem `__contains__`, `__iter__` ou
`__reversed__`, caem no protocolo antigo no CPython, e o compilador os
recusa, como o `for` da decisão 1.

Nas funções estruturais, o `Kind::Iterable` ganha o braço de uma classe
do aluno com `__iter__`, e o `Kind::Iterator` o de uma classe com
`__next__`. O braço do `Method::Iter` faz o que o `iter_from` faz. O
`takes` do `Kind::Iterable` dá `true` a toda classe, e hoje uma classe
do aluno com `__iter__` cairia no `unreachable` do fim da função. Por
isso o commit 4, que aceita o `__iter__`, faz o `may_reach` dar `true` a
essa classe, e o programa é recusado até o commit 6 trazer o braço.

#### O protocolo como união fechada

Um valor de um `Protocol` do aluno continua uniforme. O que muda é o
conjunto de tipos que ele pode guardar. Hoje são as classes do aluno, e
o compilador recusa na declaração o protocolo que um builtin satisfaz.
Com a união fechada, entram também as cópias do prelude, como uma
`list[int]` num protocolo com `__len__`, e os tipos sem `class`.

As classes do aluno e os tipos sem `class` são conhecidos antes da
lowering. As cópias só aparecem durante a lowering, e um uso do
protocolo baixado antes da coerção de uma `list[str]` não veria a cópia.
Por isso toda operação sobre um valor de protocolo é a chamada de uma
função gerada pelo `late_call`, que a lowering declara no primeiro uso e
escreve no ponto fixo, como o `uniform_truth` e as funções estruturais.
A função tem um braço por classe, por cópia e por tipo sem `class` que
pode chegar ali, e o braço é a operação que o compilador faria sobre um
valor daquele tipo.

Uma cópia não guarda o tipo do checker, só a `Rep` dos argumentos, e uma
`list[int | str]` e uma `list[object]` dividem a mesma cópia. O braço de
uma classe ou de uma cópia existe então quando a operação baixa para
ela, como no `may_reach` das funções estruturais, e não por uma consulta
ao checker. Uma cópia que pode chegar ali e não baixa a operação recusa
o programa no primeiro uso.

O fork ganha uma consulta, `builtins_satisfying(model, protocol)`, que
diz quais tipos sem `class` satisfazem o protocolo, entre `bool`,
`int`, `float`, `str`, `None` e as funções. Ela toma o lugar do
`builtin_satisfies`. O `type`, o `range`, o `set`, o `frozenset`, a
tupla e o `BaseException` são cópias ou classes do prelude e entram pelo
caminho das cópias. Um objeto de classe que satisfaz o protocolo
continua recusado, como no item 41. Um protocolo que um `IntEnum` ou um
`StrEnum` satisfaz continua recusado na chamada, porque o braço do `int`
chamaria o método do `int`, e não o `def` do enum.

O `protocol_call` do item 41 faz o `Stmt::Switch` no lugar da chamada, e
o `call_positional` preenche ali os defaults do método da classe. A
função gerada só tem os parâmetros da IR, e preencher os defaults a
partir deles é código novo. Por isso a troca vai em dois commits. O
primeiro leva o `protocol_call` para uma função gerada sobre as classes
do aluno, com o mesmo comportamento. O segundo acrescenta as cópias e os
tipos sem `class` e muda os lugares que supõem um objeto:

- o `always_object`, que hoje dá `true` a todo protocolo e faz o `is`
  comparar por referência, o que deixa de valer com um `int` no valor;
- o `hashable_in` e o `holds_any_class`, que tratam o protocolo à parte.

#### Os métodos especiais num `Protocol`

O `check_protocol_method` deixa de recusar os métodos especiais. Cada
operação sobre um valor de protocolo vira a função gerada da seção
anterior, com o braço que a lowering já sabe fazer sobre o tipo do
braço:

- os de um operando, `len`, a verdade, `-`, `+`, `~`, `abs`, `round`,
  `int`, `float`, o `__index__` de um índice, `iter`, `next`, `reversed`
  e o `for`;
- `x[i]`, `x[i] = v`, `del x[i]` e `in`;
- os operadores de dois operandos, as atribuições como `+=` e as
  comparações de ordem, com o protocolo num lado ou nos dois;
- o `with` sobre um valor de protocolo, pelo `__enter__` e pelo
  `__exit__`.

O braço de dois operandos é a lowering de hoje sobre os dois tipos, e
ela já segue a regra do CPython. O operando da direita de uma subclasse
estrita da classe da esquerda vai primeiro quando a subclasse redefine o
método refletido, e nas comparações vai primeiro mesmo com o método
herdado. O `<` cai no `__gt__` do outro lado mesmo com os dois do mesmo
tipo. O `+=` usa o `__iadd__` do tipo real do braço, mesmo que o
protocolo só declare `__add__`, e assim o braço de uma lista muda a
lista no lugar e aceita qualquer iterável. A mensagem de um tipo sem o
operador diz `+=`. Os testes conferem cada uma dessas regras sobre um
valor de protocolo.

Com o protocolo nos dois lados, a função usa o `switch` aninhado do
`class_pairs_body`. Um par cujos tipos não têm o operador um para o
outro, como `int < str`, não ganha braço, e todos esses pares caem num
braço só, que lança o `TypeError` do CPython com os nomes dos dois tipos.
O tamanho cresce com o número de tipos mais o número de pares válidos.

O `==`, o `!=`, o `hash`, o `str`, o `repr` e o `print` de um valor
uniforme já têm um braço por classe do programa e não mudam. O `hash(p)`
deixa de ser recusado, e o braço de um tipo sem `hash` lança o
`TypeError` do CPython, como o `hash` de um valor uniforme faz hoje.

#### O `Protocol` com `__call__`

O plano do item 41 dava a um
protocolo cujo único membro é `__call__` a `Rep::Func` da assinatura,
com o objeto guardado como o método ligado. Um método ligado muda o que
o programa vê, porque o `print`, o `type` e o `is` de um valor do
protocolo dariam os do método, e não os do objeto:

```python
fs: list[F] = [Soma(1), dobro]
print(fs[0], type(fs[0]).__name__, fs[0] is s)   # Soma(1) Soma True
```

Por isso esse protocolo segue o caminho dos outros. O valor é uniforme,
a função do aluno é um tipo sem `class` que o satisfaz, e a chamada
`p(x)` é a função gerada com um braço por classe com `__call__` e um
braço por tipo de função. Um parâmetro do `__call__` com default lê o
default do próprio valor, que o item 44 guarda nele.

#### Fora do item

- O `for`, o `in` e o `reversed` sobre uma classe que só tem
  `__getitem__` e `__len__`, que o compilador recusa.
- O `iter(f, sentinela)` de dois argumentos.
- O `Protocol` genérico, que fica com as classes genéricas, e o
  `Protocol` que herda de outro.
- O `isinstance` com um protocolo `@runtime_checkable`, com
  `Iterable` e com `Iterator`.
- A classe do aluno que herda de `Iterator[T]` ou de `Iterable[T]`, que
  ganha o `__iter__` da base.
- A chamada explícita de um método especial, como `it.__next__()`.
- O `in` sobre um `Iterable` que não é `Sequence`, como no item 24.
- A função com `yield` como `__iter__`, e o `next()` sobre uma
  expressão geradora guardada, que é a função com `yield`.

#### As medidas

O `measure_iterators` ganha casos com limites, cada um pelo `shortest`
de várias rodadas e descontada a rodada vazia:

1. Um laço de dez milhões de `next(it)` sobre o `iter()` de uma lista
   guardado como `Iterator[int]`, a até 1,5 vez o `for` sobre o mesmo
   `Iterator[int]`.
2. Um `for` de dez milhões de itens sobre iteradores do aluno, com duas
   classes alternadas, como na medida do item 23, porque as classes com
   item `int` dividem o mesmo `NextIter` e o mesmo `call_ref`. O limite é
   1,2 vez um `while` sobre as mesmas classes que chama um método comum
   que devolve uma flag.
3. Um milhão de `for` sobre um iterador do aluno de três itens, onde
   pesa o `raise` do fim e as duas alocações. O limite é o tempo do
   CPython, como no caso das expressões geradoras curtas.
4. Um laço que soma `len(p)` de um valor de protocolo com `__len__`, que
   guarda ora uma lista, ora um objeto do aluno, a até 1,1 vez o `len` de
   um `Sequence[int]` com a mesma alternância.
5. Um laço de chamadas de método sobre um valor de protocolo, que entra
   antes do commit 9 e fica a até 3% do tempo de antes.

Os casos que já existem têm que ficar a até 3% do tempo antes dos commits
1, 6, 7 e 11, que mudam o `for`, as funções estruturais e os protocolos.

O portão de tamanho de sempre, o nível 0 com até 1% a mais nos três
programas e o corpus com até 1% a mais, roda em todo commit, mas o
corpus quase não usa o que o item traz. Por isso o portão ganha três
programas do item, com o tamanho medido no commit que os introduz e no
máximo 1% a mais nos commits seguintes. O primeiro é o `Lookahead` do
pygments com `next()` sobre `enumerate(map(...))` e `zip`. O segundo é um
protocolo de ordem que `int`, `float`, `str` e três classes satisfazem,
com o protocolo nos dois lados. O terceiro é um protocolo com `__len__` e
`__iter__` que guarda listas, `dict` e classes. Fora de um desses
limites, de tempo ou de tamanho, o item volta ao usuário.

#### Os testes

Os testes vão em `compiler/tests/run/iterators.rs`, num arquivo novo
`user_iterators.rs` e em `protocols.rs`, e cada um compara com o
CPython. Os casos de borda:

- `next` sobre cada iterador do prelude, com e sem default, depois do
  fim, e um default de outro tipo, como `next(it, None)` com `it:
  Iterator[int]`;
- o `StopIteration` com mensagem de uma função de `map` através de
  `enumerate`, de `zip` com e sem `strict` e de `filter`, pelo `next()` e
  pelo `for`, o `ValueError` do `zip` com `strict` com "longer" e com
  "shorter" e sem contexto, e o `__bool__` do aluno no `filter(None,
  ...)` que lança `StopIteration`;
- `iter(it) is it`, `type(iter(xs))`, `iter(obj) is obj` e o `__iter__`
  que devolve outro objeto, um iterador do prelude ou um `Iterator[T]`;
- o `__next__` que lança outra exceção, com o traceback em cada
  consumidor, com as marcas do CPython sob o iterável do `for`, sob o
  `enumerate(c)`, sob os alvos do desempacotamento, sob o `in`, no
  `print(*c)`, sem marcas no `list(c)` e com o quadro `<genexpr>`, e
  sem quadro do prelude;
- o `__next__` que chama `next()` sobre um campo, como o `Lookahead` do
  pygments;
- o `__next__` que volta a dar itens depois de um `StopIteration`, sob
  `list`, `enumerate` e `zip`;
- uma exceção depois do `for` e depois de `next(obj, d)`, que não ganha o
  `StopIteration` como contexto, e uma subclasse de `StopIteration` que
  termina o `for` e o `next(obj, d)`;
- o `next(it)` dentro de uma expressão geradora, com o `RuntimeError` da
  PEP 479, e dentro de uma compreensão de lista, sem ele;
- o iterador do aluno em cada consumidor, numa compreensão, num
  desempacotamento com as duas mensagens de tamanho errado, no `in`, e o
  `__iter__` herdado por uma subclasse;
- o `__len__` do aluno chamado pelo `list`, pelo `tuple`, pelo `sorted`,
  pelo `[*c]` e pelo `extend`, com um `__len__` que lança e um que
  devolve um número negativo;
- um protocolo com cada método especial, guardando uma classe do aluno,
  uma lista, um `dict`, um `str`, um `int`, um `bool`, uma função e
  `None`, e um protocolo de ordem com os dois operandos de tipos
  diferentes, com o `TypeError` do CPython, a ordem das mensagens do
  `sorted` e do `max`, a subclasse à direita e o `<` que cai no `__gt__`;
- o `+=` sobre um valor de protocolo que guarda uma lista e uma classe
  só com `__add__`;
- a cópia que só aparece depois do primeiro uso do protocolo, numa
  função definida depois;
- o `is` entre valores de um protocolo que guarda `int`.

As sondas `iter_next` e `user_iter` saem da lista do `probes.rs`.

#### Os commits

1. `compiler: add __next__ and next_or to the iterators of the prelude`,
   com o `next()` sobre um iterador de classe conhecida, o `__next__` de
   cada iterador que embrulha outro, o `has_next` sobre o `__next__`, o
   prelude fora da recusa do `plain_form` e as medidas 1 e 5.
2. `compiler: guard a generator in a program that calls next`, com a
   regra pelos nós `Name` no programa e nos doctests.
3. `compiler: lower iter as a value`, com o `Method::IterValue`.
4. `compiler: lower next over a uniform Iterator`, com o `Method::Next`
   e o `Method::NextOr`. Sonda `iter_next`.
5. `compiler: accept __iter__ and __next__ in a class of the program`,
   com o `COMPILED_SPECIAL`, o `check_special`, o `iter()`, o `next()` e
   a função gerada do `next(obj, d)`, e o `may_reach` que recusa a classe
   nas funções estruturais.
6. `compiler: bind a method by its slot and its name`, que separa do
   `bound_method` a parte sem o nó do atributo.
7. `compiler: add NextIter for a for over an object with __iter__`, com
   o `for_loop`, o `iterator_item` e os consumidores, e as medidas 2 e 3.
   Sonda `user_iter`.
8. `compiler: call __len__ of an iterable before list and tuple`, com o
   `sorted`, o `[*c]` e o `extend`.
9. `compiler: take a class of the program in Iterable and Iterator`, com
   o `NextIter` fora dos braços.
10. `compiler: lower in over an object with __iter__ alone`, com a
    recusa do `in` e do `reversed` sobre o protocolo antigo.
11. `compiler: call a method of a Protocol by a generated function`, com
    as classes do aluno e o comportamento de hoje.
12. `compiler: ask the checker which builtins satisfy a Protocol`, com o
    commit do fork e o `Cargo.lock`.
13. `compiler: take the copies and the builtins in a Protocol`, que tira
    o `builtin_satisfies` e muda o `always_object`, o `hashable_in` e o
    `holds_any_class`. Medida 4.
14. `compiler: lower the unary special methods of a Protocol`, com
    `len`, a verdade, `iter`, `next`, o `for`, `[]`, `[]=`, `del` e `in`.
15. `compiler: lower the operators of a Protocol`, com as atribuições e
    as comparações de ordem.
16. `compiler: lower with over a value of a Protocol`.
17. `compiler: call a value of a Protocol with __call__`.
18. `docs: record what the implementation of items 27 and 50 changed`.

O commit 11 vem antes dos métodos especiais porque o braço de uma cópia e
de um escalar sai da mesma função gerada. O `check_protocol_method` só
aceita os métodos especiais de cada commit, e o resto continua recusado
até o commit que o traz.

#### O que a revisão mudou

Três revisores leram o plano em 5/dez/2026, um do código, um da
semântica do CPython e um do custo. A consulta ao fork sobre as cópias
saiu, porque uma cópia não guarda o tipo do checker, e o braço passou a
existir quando a operação baixa. O `Protocol` com `__call__` deixou de
ser uma `Rep::Func`, porque o método ligado mudava o `print`, o `type` e
o `is` do objeto. Entraram o commit do método ligado sem o nó, o do
`__len__` antes do `list`, a separação do `protocol_call` em dois
commits, a recusa do `in` e do `reversed` sobre o protocolo antigo, o
`may_reach` que fecha a janela entre os commits 5 e 9 e a guarda pelos
nós `Name`. As medidas ganharam limites, o caso dos iteradores curtos,
as classes alternadas e os programas do portão de tamanho.

#### O que a implementação mudou

O commit da guarda da PEP 479 veio primeiro, porque o `next` do prelude
lança `StopIteration` e a guarda olhava o texto do programa. O prelude
não ganhou o `next_or`, o `has_next` sobre o `__next__` nem o
`Method::NextOr`. O `next_or` genérico do `Iter` copiado no contexto de
um `Map` errava o tipo do item, e o `next(it, d)` virou uma função
gerada que chama o `next` dentro de um `try` e dá o default para um
`StopIteration`. O `extend` com uma classe do aluno continua recusado,
porque o `extend` do prelude só aceita uma lista, como já acontecia com
`xs.extend(range(3))`, e o `xs += 'ab'` tem o mesmo limite.

A chamada de um método de um protocolo usa uma função tardia com escopo
próprio, cujas variáveis escondidas são locais dela, e na revisão toda
função tardia passou a ter escopo próprio. Uma cópia do prelude ganha um
braço quando o tipo do CPython tem cada método do protocolo, pelas
tabelas de atributos de `names.rs`, e o enum `CopyKind` dá o tipo
builtin de cada cópia. Uma tabela junta vários tipos do CPython, como o
`type` com o `EnumType` e todas as exceções, e o prelude não tem todo
método do CPython, como o `add_note`. Por isso o braço de uma cópia que
não baixa para o programa quando roda, com um `Limit`, em vez de recusar
o programa. O `holds_any_class` não
mudou, porque já contava as cópias. O `hash(p)` passou a valer no commit
13, como o de um valor de tipo desconhecido, e o `is` entre dois valores
de um protocolo que um `int` satisfaz não tem teste, porque o checker já
o recusa.

O commit 14 virou três. O `protocol_op` saiu do `protocol_call` num
commit próprio, os métodos especiais de um operando vieram depois, e o
`'a' in range(3)`, que o `__contains__` da cópia recusava, passou ao
`contains_object`. O commit 15 virou quatro, com a ordem, o `CopyKind`,
a aritmética e os operadores de um operando. A ordem vai ao
`richcompare` do prelude, que já ordena dois valores uniformes como o
CPython, e não ao `switch` aninhado do `class_pairs_body`. A aritmética
e as atribuições como `+=` passam pelo `protocol_arith`. Entre dois
tipos builtin, a tabela `builtins_have` escolhe entre a lowering de hoje
e o `TypeError` com a mensagem do CPython. Um par com um objeto do aluno
que a lowering recusa vai ao `binary_op` ou ao `inplace_op` do prelude.
Um par de cópias que a lowering não junta, como uma lista de `int` e um
`str` no `+=` de um protocolo de `Self`, para o programa quando roda,
porque recusá-lo recusaria quase todo `+=` desse protocolo. O resultado
do `+=` é um valor uniforme, porque o `__iadd__` real pode dar outro
tipo que o do checker. O `+=` é recusado quando uma classe que satisfaz
o protocolo tem o `__iadd__` e o protocolo não o declara, porque o
checker dá ao alvo o tipo do `__add__`. O `abs`, o `round`, o `int`, o
`float`, o `__index__` e o `reversed` sobre um protocolo continuam
recusados. Um método do aluno que recebe um operando de outro tipo, como
`'a' < V(1)`, para o programa com o limite que já existia, onde o
CPython lança `AttributeError`.

O `with` chama o `__enter__` e o `__exit__` pelo `protocol_op`, e um
`with` cujas classes têm todas um `__exit__` que dá `None` termina a
função que retorna no corpo. O `Protocol` com `__call__` usa o
`protocol_op_with`, que recebe o número de argumentos da chamada e põe
um braço para cada tipo de função que a chamada aceita. Quando a chamada
de uma função desse tipo não baixa, o braço para o programa quando roda.
O `int`, o `abs` e o `print` como valor e a classe como valor do
protocolo continuam recusados.

A medida 1 tem duas variantes, o `next` sobre um `map` no commit 1 e o
`next` sobre um `Iterator[int]` no commit 4, que deu 1,06 vez o `for`. A
medida 2 ficou perto de 1,0 vez o `while` em duas rodadas e deu 1,27 vez
numa terceira. A medida 3 ficou abaixo do CPython. A medida 4 passou ao
commit 14, que trouxe o `len` sobre um protocolo. A medida 5 não decide
os 3%, porque o mínimo subiu 6% e a mediana caiu 4%, e a variação da
máquina é maior que a diferença. Os três programas do portão de tamanho
não viraram teste e foram medidos à parte. O segundo tem 101481 bytes e
o terceiro tem 93380.

Quatro problemas achados no caminho ganharam commits próprios. O `Self`
numa anotação de um método de um `Protocol` era recusado. Um `set` e um
`frozenset` uniformes não se ordenavam. A repetição de uma tupla de
tamanho variável recusava uma contagem `bool`. Um global do programa com
o nome de uma função do prelude, como `same`, mudava a igualdade de
listas, porque o prelude via os globais do programa.

### O achado 26 do `/simplify` dos itens 27 e 50

O `/simplify` dos itens 27 e 50 deixou no `PENDING.md` dois achados de
desenho. O 26 diz que o `abs`, o `round`, o `int`, o `float`, o
`__index__` e o `reversed` continuam recusados sobre um valor de
`Protocol`. O 25 diz que cada uso de um protocolo escreve uma função
própria. Os dois tinham um plano juntos, com a operação como um dado e
uma tabela de funções compartilhadas. Três revisores leram esse plano em
6/dez/2026, e o usuário decidiu fazer só o 26, pelo mecanismo de hoje.

O braço de hoje baixa de novo o nó do uso, com o valor do braço no lugar
do valor do protocolo. Por isso ele é correto por construção, porque lê
tudo o que o checker sabe do nó. A tabela pedia um braço que só lê
valores, e a chamada de método, a chamada de um valor, os operadores e o
`[]` leem o nó em dezenas de lugares. Fazer isso só para o protocolo
deixaria duas lowerings de cada operação, uma pelo nó e outra pelos
valores. O 25 volta ao `PENDING.md` como a separação, em todo o
compilador, entre o que a lowering lê do nó e o que ela faz com os
valores, que resolveria junto o 25, o 27 e o 31.

#### Os seis métodos

O `LOWERED_SPECIAL` ganha `__index__`, `__abs__`, `__round__`,
`__int__`, `__float__` e `__reversed__`, cada um no commit da sua
operação. Os tipos que satisfazem cada protocolo, no CPython 3.13 e no
checker:

| método         | builtins que o têm                                 |
|----------------|----------------------------------------------------|
| `__index__`    | `int`, `bool`                                      |
| `__abs__`      | `int`, `bool`, `float`                             |
| `__round__`    | `int`, `bool`, `float`                             |
| `__int__`      | `int`, `bool`, `float`                             |
| `__float__`    | `int`, `bool`, `float`                             |
| `__reversed__` | `list`, `dict`, as três views, `range`, e no checker também `str` e tupla |

O typeshed põe o `__reversed__` no `Sequence`, e por isso o checker
aceita um `str` e uma tupla num protocolo de `__reversed__`, embora os
dois não tenham o método no CPython. O `reversed` deles vai pelo
protocolo de sequência. O `str` ganha o braço pelo `builtins_satisfying`,
que segue o checker. A tupla é uma cópia, e o `declare_protocol` só dá o
braço de uma cópia quando a tabela de atributos do CPython tem cada
método, e a da tupla não tem `__reversed__`. O `declare_protocol` passa a
contar o `__reversed__` na tupla, como o typeshed faz. A chamada
explícita `p.__reversed__()`, que daria `AttributeError` num `str`,
continua recusada, como toda chamada explícita de um método especial de
um protocolo.

Cada builtin hoje baixa o argumento dentro da função que o baixa, como o
`abs` chama o `self.expr(arg)`. Cada um se divide em duas funções, como
o `len` e o `len_of`: a que baixa o argumento e testa o protocolo, e a que
recebe o valor, que é o braço. O `ret` vem do tipo que o checker dá à
chamada, pelo `value_rep`, como no subscript. Um `float` do programa é
uniforme e guarda um `int`, e por isso o braço de um `int` num protocolo
`-> float` dá o `int`, como o CPython, e não um `float`. Um `bool` vai no
seu braço antes do braço do `int`, como hoje, e `abs(True)`,
`round(True)` e `int(True)` dão `1`, e `float(True)` dá `1.0`.

As operações:

- O `__index__` entra no `int_value`, que já recebe o valor e o nó, e o
  braço é o `int_value` do valor do braço. Por ele passam o índice, a
  fatia, o `range`, o `math.factorial` e o `chr`. O `digits` do `round`
  ganha o caso do protocolo, que vai ao `int_value`. O `has_method` e o
  `has_index` passam a responder pelo protocolo que declara o método,
  para que o `held_operands` guarde o operando e o converta depois do
  último, como o CPython faz em `xs[p:f()]` e em `range(p, f())`. A
  repetição `xs * p` passa pelo `protocol_arith` e funciona quando o
  `__index__` entra no `LOWERED_SPECIAL`. Um argumento de um método do
  prelude, como `xs.pop(p)`, passa pelo `int_arg` e continua recusado.
- `abs(p)` vai ao braço do `abs`, que dá o `IntAbs`, o `FloatAbs` ou o
  `__abs__` da classe.
- `round(p)` e `round(p, n)` usam o `protocol_operands`, o `protocol_op`
  e o `substituting`, como o subscript, porque o `n` é um segundo
  operando, baixado uma vez antes do teste do tipo. O braço de uma classe
  recebe o `n` como ele é, e só os braços de `int` e `float` chamam o
  `__index__` dele, como o CPython.
- `int(p)` e `float(p)` vão ao braço do `int` e do `float`, que usam o
  `__int__` ou o `__float__` antes do `__index__`, como hoje.
- O `math` de um protocolo entra no `math_number`, e cada braço dá o
  `float` do valor, pelo `float_value` ou pelo `float_of`. O
  `math.floor`, o `math.ceil` e o `math.trunc` de um `int` passam pelo
  `float` e são exatos, porque o `int` do compilador tem 31 bits.
- `reversed(p)` vai ao braço do `reversed`. O `reversed` de um protocolo
  de `__len__` e `__getitem__`, que já pode ser declarado, passa a
  compilar quando só builtins e cópias o satisfazem.

#### O que continua recusado

- `round(p, n)` com um `n` que pode ser `None` e não é o literal `None`,
  como hoje. O `round(p, None)` literal é o `round(p)`.
- `round(p, q)` com `p` de uma classe e `q` de outra classe com
  `__index__`, porque o `special_round` só aceita um `n` `int`.
- O `__index__` e o `__int__` que dão um `bool`, e o `__float__` que dá
  um `int`, que o `check_special` já recusa na classe, porque o CPython
  escreve um `DeprecationWarning` ou lança `TypeError`.
- Um protocolo que um `IntEnum`, um `IntFlag` ou um `StrEnum` satisfaz,
  como em toda operação de protocolo, porque o braço do `int` ou do `str`
  chamaria o método do builtin, e não o `def` do enum. Todo protocolo de
  número é satisfeito por um `IntEnum` e um `IntFlag`, e o de
  `__reversed__` por um `StrEnum`.
- O `reversed(p)` de um protocolo de `__len__` e `__getitem__` que uma
  classe do programa sem `__reversed__` satisfaz, como o `reversed` dessa
  classe hoje.
- Uma classe como valor, como a de um `Enum`, que satisfaz um protocolo
  de `__reversed__` pela metaclasse, e que o `check_class_object` já
  recusa.

#### Fora do item

- O `SupportsAbs`, o `SupportsIndex`, o `SupportsInt`, o `SupportsFloat`
  e os outros protocolos de `typing`, que ficam com o `Protocol` genérico
  e com o `typing` que o compilador aceita.
- O `abs`, o `round`, o `int` e o `float` de uma união `A | B` de classes
  do aluno, que o compilador recusa hoje.
- O `int_arg`, que recusa um protocolo num argumento `int` de um método
  do prelude.
- O `DeprecationWarning` do `~` sobre um `bool`, que o compilador não
  escreve, já antes deste item. Ele vai para o `PENDING.md`.

#### As medidas

O portão de tamanho de sempre roda em todo commit, o nível 0 com até 1% a
mais nos três programas e o corpus com até 1% a mais. Um protocolo que
declara um dos seis métodos é recusado hoje na declaração, e cada braço
novo só existe para um valor uniforme de protocolo, então nada muda num
programa que compila hoje. O `reversed` de um protocolo de `__len__` e
`__getitem__` é a exceção, e passa de recusado a aceito. Por isso o item
não tem medida de tempo.

#### Os testes

Os testes vão em `compiler/tests/run/protocols.rs`, e cada um compara
com o CPython. Cada método tem um protocolo que guarda uma classe do
aluno e os builtins da tabela acima, e os casos:

- o `__index__` em `xs[p]`, `xs[p:q]`, `range(p)`, `[0] * p`, `p * [0]`,
  `math.factorial(p)` e `round(x, p)`, com `repr(range(p))` de um `True`,
  que é `range(0, 1)`, e a ordem do CPython em `xs[p:f()]`,
  `range(p, f())` e `xs[a:b:p]`, com um `__index__` e um `f` que
  escrevem;
- a recusa de `xs.pop(p)`;
- `abs` de `-3`, de `True`, de `-0.0` e de uma classe;
- `round` de `2.5`, `3.5`, `-0.5` e `True`, `round(p, 1)`,
  `round(-0.4, 0)`, `round(15, -1)`, `round(25, -1)`, `round(-15, -1)`,
  `round(5, -1)`, `round(2.675, 2)`, `round(True, 1)`, `round(True, -1)`,
  `round(p, None)` e `round(p, True)`, com o `__round__` da classe que
  escreve o `n` que recebe;
- `round(p, q)` com `p` de builtins e `q` de uma classe com um
  `__index__` que escreve, e a recusa com `p` de uma classe;
- `abs(p)` e `round(p, 1)` com `p` que guarda um `int` num protocolo
  `-> float`, que escrevem um `int`;
- `int` de `-3.9`, de `True`, de uma classe só com `__index__` e de uma
  classe com `__int__` e `__index__`, e `float` de uma classe com
  `__index__` e `__float__` num protocolo que só declara `__index__`;
- `int(p)` e `round(p)` de `inf` e de `nan`, com o `OverflowError` e o
  `ValueError` do CPython;
- `math.sqrt(p)` e `math.floor(p)` de uma classe com `__float__`, de um
  `int` e de um `float`;
- `list(reversed(p))` de uma classe, de uma lista, de um `str`, de uma
  tupla, de um `range`, de um `dict` e das três views, e de um protocolo
  de `__len__` e `__getitem__` que só builtins satisfazem;
- um `__float__` que lança, com o traceback em `x = float(a) +
  float(b)`, numa expressão de várias linhas e em `y = float(p)`, onde o
  CPython 3.13 não sublinha a chamada;
- a recusa de um protocolo de `__index__` num programa com um `IntEnum` e
  com um `IntFlag`, e de um protocolo de `__reversed__` com um `StrEnum`.

#### Os commits

1. `compiler: lower the __index__ of a Protocol in int_value`, com o
   `digits`, o `has_method` e o `has_index`.
2. `compiler: lower abs of a Protocol`.
3. `compiler: lower round of a Protocol`.
4. `compiler: lower int of a Protocol`.
5. `compiler: lower float of a Protocol`.
6. `compiler: lower the math functions of a Protocol`.
7. `compiler: lower reversed of a Protocol`, com o `__reversed__` da
   tupla no `declare_protocol`.
8. `docs: record what the implementation of finding 26 changed`, com o
   `PENDING.md` sem o achado 26, com o 25 reescrito e com o `~` sobre um
   `bool`.

O `__index__` vem primeiro porque os testes do `int`, do `float` e do
`round` usam um protocolo que o declara.

#### O que a revisão mudou

O primeiro plano juntava o 25 e o 26, com um enum `ProtocolOp`, um braço
que só lê valores e uma tabela de funções compartilhadas por chave. O
revisor do código mostrou que a chamada de método, a chamada de um
valor, os operadores e o `[]` leem o nó em dezenas de lugares, que a
chave proposta deixava de fora fatos do checker, como o `is_int_only` e o
`is_number_union`, e que passar os literais como parâmetros recusaria
`p[0]` sobre uma `NamedTuple`. O revisor do custo mediu que o ganho de
tamanho fica no `len` e no `for`, perto de 1 KB por uso, e que o de um
método fica entre 35 e 160 bytes. O usuário decidiu fazer só o 26.

Na segunda leitura, o revisor do código achou que a tupla não tinha
braço no `reversed`, que o `math` não passava pelo `float_of`, que o
`round(x, p)` não chegava ao `int_value`, que a repetição vai pelo
`protocol_arith` e que o `held_operands` não via o protocolo, o que
trocaria a ordem do CPython. O revisor da semântica conferiu a tabela dos
métodos, o `round` que passa o `n` como é ao `__round__` de uma classe,
o `IntFlag` e o `StrEnum` na recusa, e o traceback, que não sublinha
`y = float(p)`. Os commits se dividiram por operação, com o `__index__`
primeiro.

#### O que a implementação mudou

O plano dizia que o `int_arg` recusava um protocolo num argumento de um
método do prelude, e ele não recusava num parâmetro `int | None`, como o
de `list.pop`. Esse parâmetro é uniforme, e o valor do protocolo chegava
ao prelude como era, o que dava `[1, 2].pop(p)` errado. O `prelude_arg`
passou a recusar um valor de protocolo num parâmetro de um número, pelo
`ArgKind` de cada argumento, no commit do `__index__`.

O teste do protocolo nos builtins ficou num lugar só, o
`protocol_builtin` do `split_call`, para o `abs`, o `float`, o `int`, o
`iter`, o `len`, o `reversed` e o `round`. Os argumentos rodam uma vez, e
cada braço baixa a chamada de novo com o valor do seu tipo, sem dividir
cada builtin em duas funções. O `late_call` restaura o `converting` numa
rodada posterior, e por isso o braço chama o `float_of` e o `index_of`
como o código fora de um protocolo. O `result_rep` dá o `ret` das
operações de um protocolo que não dão sempre um `int` ou um `float`.

O `StrEnum` num protocolo de `__reversed__` é recusado antes, pelo
`check_class_object`, porque a classe do enum satisfaz o protocolo pela
metaclasse. O `reversed` de um protocolo de `__len__` e `__getitem__`
que uma classe sem `__reversed__` satisfaz é recusado com "an iterable
of this type". O teste do `__trunc__` saiu do `math`, porque o checker
pede o `__trunc__` no `math.trunc` de um protocolo.

O tamanho do nível 0 e do corpus não mudou em nenhum dos sete commits.

### Os itens 51 a 54, os módulos do programa

O item traz o `import m`, o `from m import x`, o `as`, o pacote com
`__init__.py`, o import relativo e o `import` dentro de uma função,
quando `m` é um arquivo do programa. Ele traz também o `__name__` de cada
módulo, o corpo de cada módulo na ordem do CPython, as mensagens do
import circular, o traceback com o arquivo de cada módulo e o nome
qualificado de uma classe de outro módulo, como em `m.Erro: x`. O
programa inteiro continua num módulo wasm, como a seção "Os módulos do
programa" decidiu. A referência é o CPython 3.13.5.

Hoje o compilador recebe só o arquivo principal, e um `import` só põe 1
num `i32` que diz que o nome tem valor. As funções e as classes já têm
chave de arquivo e intervalo. Os nomes do programa vivem em mapas planos:
`Vars.ids`, `Funcs.names`, `Funcs.redefined`, `Classes.names`, `Imports`,
`assigned_globals`, `unbound_globals` e `type_forms`.

#### A lista de módulos

Cada módulo do programa que um import alcança vira uma `Unit` com o nome
pontuado. O lowering parte do principal e segue cada import, também os
de dentro de uma função, com o `resolve_module` do checker e o
`ModuleName::from_identifier_parts` para o relativo. `import a.b` alcança
`a` e `a.b`. O `Imported.module` passa a guardar o módulo resolvido no
lugar do texto, porque `from .math import f` não é o `math` da
biblioteca.

O `visit_module` do engine não visita o pacote pai. Com `import a.b`, um
erro de tipo em `a/__init__.py` passa pelo checker, e o comando `test`
não leva o arquivo para o projeto em memória. Um commit do engine corrige
isso antes dos pacotes.

O compilador recusa, no import:

- o arquivo principal, que o CPython roda uma segunda vez com outro nome;
- um módulo cujo último nome é `__init__`, como `from .__init__ import
  K`, que também roda o arquivo uma segunda vez;
- um módulo que resolve para um `.pyi`, porque o CPython roda o `.py`;
- um módulo de topo com um nome que o CPython já tem antes de olhar o
  diretório do programa, como `os`, `io` e `stat`, ou que o `traceback`,
  o `dataclasses`, o `enum` e o `typing` importam depois, como `copy`,
  `operator` e `textwrap`. A lista fica fixa em `cpython/names.rs`, sem
  os nomes que vêm só da instalação;
- um submódulo com o nome de um builtin, como `a/max.py`, que esconde o
  builtin dentro do `a/__init__.py` depois do import;
- um pacote de namespace, sem `__init__.py`.

#### Os nomes e as declarações

O campo `prelude: Option<&str>` da `Unit` vira um tipo com dois casos, o
módulo do programa com o nome dele e o módulo do prelude. Os mapas por
nome vão para um `Namespace` de cada módulo do programa, que se alcança
pela `Unit` corrente. O `class_named` passa a contar as classes de mesmo
nome só no `Namespace`. O `attr_ranges` vale para todo módulo do
programa, e o `docstring.function` e o `module_copy` dos doctests só para
o principal.

O `Declared` e o `Protocol` ganham a `Unit` deles, porque o código que
usa o `def` de uma classe com o `self.model()` corrente perguntaria ao
arquivo errado.

O `satisfies` e o `class_object_satisfies` do fork do ruff recebem dois
nós e um modelo só, e passam a receber o modelo de cada nó. O statement
de um `Protocol`, que hoje não emite nada, ganha a flag de uma classe,
que a leitura num ciclo e a sugestão do `NameError` usam.

As declarações rodam em fases, cada uma por todos os módulos: os
imports, os protocolos, as classes pela MRO, os campos, os métodos, as
funções, as variáveis, as variáveis importadas, as cópias dos doctests e
os `None` pendentes. Módulo a módulo não serve. O `declare_methods` e o
`declare_fields` percorrem todas as classes a cada chamada, um
`obj.x = 1` num módulo pode escrever num campo de uma classe de outro, e
num ciclo nenhuma ordem dos módulos põe a base antes da subclasse.

O `stop_iteration`, que decide a guarda da PEP 479, passa a olhar todos
os módulos. O contador da ordem dos globais, que o limite de 750
candidatos do `NameError` usa, passa a ser um por módulo. O
`MODULE_GLOBALS` de hoje é o do principal. Um módulo importado só tem
`__annotations__` com uma anotação no topo, tem o `__builtins__` por
último, e um pacote tem também o `__path__`.

Duas recusas novas valem também para um programa de um arquivo. Um nome
`__x` dentro de uma classe, que o CPython troca por `_C__x`, é recusado
quando é um nome, um import ou um atributo de módulo. Um atributo `__x` de
um objeto vale quando uma só classe da hierarquia o define e só o código
dela o usa, e as mensagens escrevem `_C__x`. Um módulo não liga,
por nenhuma forma, um nome que todo módulo tem ou que muda a busca, como
`__name__`, `__doc__`, `__spec__`, `__path__`, `__dir__` e `__getattr__`.
O `__all__` e o `__version__` são variáveis comuns. De fora, `m.__d__` só
vale para o `__name__` e para um nome que `m` atribui.

#### A carga

O corpo do principal fica em `_start`, e o de cada outro módulo numa
função `$load_m`, um `Func` como o do corpo de uma classe. O `lower()` a
baixa com o `scope` em `None`. Cada módulo tem um global `i32` de estado:

- 0, antes do import. O `$load_m` põe 1, roda o corpo, põe 2 e liga o
  submódulo no `Namespace` do pacote pai;
- 1, com o corpo rodando, e 2, com o corpo terminado. O import não roda
  nada;
- 3, com um corpo que lançou. Um `Stmt::Try` põe 3 e relança com o
  `Reraise`, e um novo import para o programa com um `Limit`.

No estado 3 o CPython roda o corpo de novo num dicionário novo, enquanto
uma função do primeiro corpo que escapou ainda lê o antigo. Os globais
do wasm não têm as duas cópias. Uma leitura de um módulo no estado 3, por
outro módulo que ficou com ele, usa as mensagens do módulo carregado.

#### O `import m` e o `m.x`

`import m` liga o nome com a flag de hoje do `Imports`, e o nome não tem
valor no wasm. Uma função nova resolve um nome ou um atributo de módulo
para a variável, a função, a classe ou o módulo, com o `Binding` que a
leitura testa. O `class_named`, o `class_read` e o `program_base` só
aceitam um nome hoje, e passam por ela. Entram `m.x`, `m.f()`, `m.C()`,
`class E(m.Base)`, `except m.Erro`, `raise m.Erro`, `isinstance(x, m.C)`,
`m.C.attr`, `m.Cor.AZUL` e `x: m.C`.

Num ciclo, o checker dá a `m.x` o tipo do fim de `m`, e o valor pode ser
outro quando a leitura roda. A leitura de `m.x` e a de uma variável
importada testam a representação e param com um `Limit` quando ela não
confere. O `m.f()` de uma função com mais de um `def` passa pelo
`redefined_call`, e um `m.C` com dois `class` é recusado.

A anotação `m.C` é uma leitura, com o `AttributeError` dela:

- num `def`, também interno, ela roda depois dos defaults;
- numa variável do módulo ou num campo, ela roda depois do valor e da
  atribuição;
- uma anotação entre aspas, a de um local, a de `self.w`, o `type T = m.C`
  e o limite de um parâmetro de tipo não são lidos;
- `X = m.C | None` e `list[m.C]` como valor são lidos no lugar deles;
- num `Protocol`, num `TypedDict` e num `NamedTuple`, `m.C` é recusado.

Um nome ligado por imports de dois módulos, como `import o1 as m` e
`import o2 as m`, é recusado. `import a.b` e `import a.c` ligam o mesmo
`a` e são aceitos.

#### O `from m import x`

O import primeiro carrega `m` e todos os submódulos da lista, e só então
lê e liga os nomes, na ordem. Quando um nome falha, os anteriores ficam
ligados. A forma do nome em `m` decide a ligação:

- uma variável vira uma variável de quem importa, com a mesma
  representação e o valor do momento do import;
- uma função ou uma classe cujo `def` ou `class` roda no máximo uma vez
  vira um apelido do mesmo `FuncId` ou `ClassId`;
- um apelido de tipo, um `NewType`, um `TypedDict` e um `Protocol` viram
  um apelido do original;
- um módulo do programa vira um apelido do módulo.

Todo uso de um apelido testa o `Binding::Import` de quem importa, e nunca
o `Binding::Func` ou o `Binding::Class` do original. Um nome que `m`
importou de outro módulo do programa segue a forma do original.

São recusados uma função com mais de um `def`, um `def` ou um `class`
dentro de um laço, um nome importado de duas origens, um ciclo de imports
de um nome que ninguém define e um nome da biblioteca que `m` importou,
como `from m import sqrt` e `m.math.pi`. As recusas de hoje de um nome
que é import, função ou classe e também variável continuam, em `m` e em
quem importa. Com elas, a representação de uma variável importada sai
direto da original.

#### O pacote e o import relativo

`import a.b` carrega `a`, depois `a.b`, e liga `a`. A expressão `a.b` lê
a flag do submódulo no `Namespace` de `a`, que só fica pronta ao fim do
corpo de `a.b`. O `from a import b`, o `from . import b` e o `import a.b
as c` não dependem dela. Quando `a` não tem o atributo, o `import_from`
do CPython procura `a.b` no `sys.modules`, e o import passa com `a.b` no
estado 1 ou 2.

Um `__init__.py` que liga um nome igual ao de um submódulo por outro meio
que o import do submódulo é recusado, porque o valor do nome depende da
ordem dos imports. O `del` de um nome de módulo também é recusado.

#### As mensagens

O `AttributeError` de `m.x` tem cinco formas, testadas nesta ordem:

1. `m` sem ponto no nome e com um nome de `STDLIB_MODULES`, em qualquer
   estado: `module 'queue' has no attribute 'g' (consider renaming
   '<caminho>' since it has the same name as the standard library module
   named 'queue' and prevents importing that standard library module)`;
2. `m` no estado 1 e sem ponto, também para o `__init__.py` de um pacote
   de topo: `module 'a' has no attribute 'fa' (consider renaming
   '<caminho>' if it has the same name as a library you intended to
   import)`;
3. `m` no estado 1 e com ponto: `partially initialized module 'pkg.x'
   from '<caminho>' has no attribute 'h' (most likely due to a circular
   import)`;
4. `x` é um submódulo no estado 1: `cannot access submodule 'x' of module
   'q' (most likely due to a circular import)`;
5. os outros casos: `module 'd' has no attribute 'f'`.

O `ImportError` de `from m import x` tem quatro formas, com as condições
1, 2, 3 e 5. A 1 e a 2 são `cannot import name 'fa' from 'a'` com o
parêntese do `AttributeError`, mas com o `repr` do caminho no lugar do
texto entre aspas simples. A 3 é `cannot import name 'h' from
partially initialized module 'pkg.x' (most likely due to a circular
import) (<caminho>)`, e a 5 é `cannot import name 'f' from 'd'
(<caminho>)`.

Sem captura, a última linha do traceback pode ganhar `. Did you mean:
'y'?`, que o `str(e)` não tem. Os candidatos do `AttributeError` são os
nomes de `m` com valor, com os dunders e os submódulos carregados. Os do
`ImportError` são os do pacote de topo, porque o `traceback.py` usa o
resultado de `__import__("p.s")`, que é `p`. Num empate ganha o primeiro
em ordem alfabética, e não o primeiro a ter valor, como no `NameError`.
Um nome com `_` sai antes da conta quando o nome errado não começa com
`_`, e com 750 nomes ou mais não há sugestão.

O CPython lê os candidatos quando monta o traceback, e um `finally` pode
dar valor a um nome antes disso. O campo da dica de uma exceção passa a
aceitar, além do texto, uma função gerada, que calcula a sugestão na hora
de escrever. O `NameError` usa a mesma função, e um local que pode mudar
depois da leitura vai para uma célula que a função captura. O texto da
mensagem depende do estado do módulo, e por isso o lançamento recebe o
objeto da exceção e a dica, e o `ImportError` não entra no `Class::ALL`,
que todo programa emite.

O `__import__` do `traceback.py` tem outro efeito. Quando o módulo do
`ImportError`, ou o pacote de topo dele, falhou e saiu do `sys.modules`,
o CPython roda o corpo de novo enquanto monta o traceback, e os `print`
do topo saem outra vez. Isso acontece num import circular, num nome que
falta durante o corpo de um pacote e num `ImportError` que só aparece
como contexto de outra exceção. O compilador não repete o corpo
e não escreve a sugestão nesse caso, e a divergência fica registrada, por
decisão do usuário de 6/dez. O `AttributeError` não tem esse efeito.

#### O `import` dentro de uma função

O `import` dentro de uma função chama `$load_m` e liga um local. Um
módulo ou um apelido não tem valor no wasm, e a flag dele é um local
escondido de `Rep::Bool`, como o `type_forms` faz com os globais. A
leitura antes do import lança o `UnboundLocalError`, e num exemplo de
doctest o `NameError`. O `attr_ranges` passa a ver os imports de uma
função. São recusados o `import` num corpo de classe, o de um nome
`global` ou `nonlocal` e a captura de um módulo ou apelido local por uma
função interna.

#### O `__name__` e o nome qualificado

O `__name__` é um `str` constante, `__main__` no principal, `__doctest__`
no principal do comando `test` e o nome pontuado nos outros. Uma escrita
de `__name__` é recusada. O `__module__`, o `repr` de uma classe, o
`repr` padrão de um objeto e as mensagens de chamada usam o nome do
módulo no lugar do `"__main__"` fixo, também no `enum.py`.

O `last_line` escreve `modulo.Classe` quando o módulo não é `__main__`
nem `builtins`, e no comando `test` também pula o `__doctest__`, como o
`_exception_line` do runner. O nome vem de um intrínseco novo ao lado do
`type_name`, porque o `Type` de uma classe só existe quando o programa a
lê como valor.

#### O caminho e a recusa

O caminho de um módulo, no traceback e nas mensagens, é o
`dirname(realpath(principal))` juntado ao caminho relativo do módulo no
`search_path` dele. O CPython faz o mesmo, e um `print(e)` mostra
o caminho. O `compile` recebe esse diretório, e não usa o `file.path(db)`,
que no comando `test` é o do projeto em memória. O principal continua
com o caminho que o usuário digitou.

O `Unsupported` ganha o arquivo, posto onde o erro sai de uma `Unit` do
programa, e o CLI mostra a recusa no arquivo do módulo. O `at_node` e o
`Asker.origin`, que hoje guardam só um intervalo, levam também o arquivo.

#### Fora do item

- Um módulo como valor, como `print(m)` e `x = m`, e a escrita e o `del`
  de um atributo de um módulo.
- `from m import *`, o `__file__`, o `__getattr__` de um
  módulo, o `importlib`, o `sys.modules` e o `__import__`.

#### As medidas

O portão de tamanho de sempre roda em todo commit, o nível 0 com até 1% a
mais nos três programas e o corpus com até 1% a mais. O `m.f()` e o `m.x`
custam o mesmo que no principal, então o item não tem medida de tempo.

#### Os testes

Os testes vão em `compiler/tests/run/modules.rs`. O
`same_as_cpython_files` esvazia um diretório do teste, escreve os
arquivos, checa com o `check_file_keeping_db` e roda o CPython com `-B`.
Ele aceita os mesmos erros de `ignore-comment` que o `compile` dos testes
aceita. Entram:

- `m.x` depois de uma escrita feita por `m`, um módulo importado por dois
  outros, e três módulos em cadeia e em ciclo, com `print` no topo;
- cada forma da lista de `m.x`, com a mesma classe `C` em dois módulos,
  uma subclasse num ciclo e uma anotação `aa.C` com `aa` carregando;
- `oa.f(g())` com `oa.f` sem valor, que lança antes de `g`;
- cada forma das mensagens, capturada e sem captura, com e sem sugestão,
  num pacote de topo, num aninhado e num módulo no estado 3;
- `from m import x` com `x` escrito depois, com um nome reexportado e com o segundo nome da
  lista sem valor, e a leitura de um apelido antes do import;
- `from p import s1, nope, s2`, que carrega `s2` antes de lançar, e
  `from . import x` com `x` no estado 1;
- `import a.b` com `import a.c`, `from .y import g`, `from ..z import w`
  e `from .math import f`;
- o `import` numa função, com a leitura antes dele, e num doctest;
- `__name__` em cada módulo e `if __name__ == "__main__"`;
- um corpo que lança, sem captura e com captura, e o segundo import;
- `pkg.inner.mod.Erro: x`, os dois `repr`, `m.C.__module__` e uma
  mensagem de chamada de `m.f`;
- o traceback de `x = 1; from z import nope` e de um `from z import (` de
  várias linhas;
- uma leitura de `m.x` num ciclo com um valor de outro tipo, que para, e
  a chamada de uma função redefinida no meio do ciclo;
- uma classe de um módulo num `Protocol` de outro, e um apelido de tipo
  importado;
- uma sugestão com empate, uma de um nome que um `finally` define e o
  limite de 750;
- um diretório com `'` no nome e um principal por link simbólico;
- cada recusa, e no CLI uma recusa com o arquivo do módulo.

#### Os commits

1. `compiler: test a program with modules beside it`.
2. `compiler: keep the names of each module in a Namespace`.
3. `compiler: give a unit the name of its module`.
4. `compiler: keep the file of a class and of a Protocol`.
5. `compiler: set a flag at the statement of a Protocol`.
6. `compiler: declare the program in phases over its units`.
7. `compiler: resolve a class or a function in one place`.
8. `compiler: count the order of the globals per module`.
9. `compiler: find the suggestion of a NameError at the traceback`.
10. `compiler: name the file of an unsupported construct`.
11. `compiler: refuse a private name in a class`, e depois `compiler:
    refuse a private attribute that CPython renames`, que a implementação
    do 11 mostrou.
12. `compiler: refuse an assignment to a global of every module`.
13. `compiler: write the module of a class`, no lugar de todo
    `"__main__"` fixo e na última linha do traceback.
14. `compiler: name the main module __doctest__ in the tests`.
15. `compiler: lower __name__`.
16. `compiler: lower import m and the variables of m`, com o `as`, a
    carga, o diretório no `compile`, as recusas do import e o
    `AttributeError`. Uma anotação `m.C` fica recusada.
17. `compiler: lower a call of a function of a module`.
18. `compiler: lower a class of a module`, com a anotação `m.C`, a ordem
    das classes pela MRO e a mudança do `satisfies` no fork do ruff.
19. `compiler: lower from m import of a function or a class`, com o `as`,
    os apelidos de tipo e o `ImportError`.
20. `compiler: lower from m import of a variable`.
21. `engine: check the parent packages of an import`.
22. `compiler: lower a package`, com a forma 4 do `AttributeError`.
23. `compiler: lower a relative import`, com o `ok_package_imports.py` de
    volta ao corpus, que falha quando um arquivo da lista compila.
24. `compiler: lower an import in a function`.
25. `docs: record what the implementation of items 51 to 54 changed`.

Os commits 2 a 4 e 6 a 8 só mudam a estrutura. Cada forma continua
recusada até o commit dela, e nenhum commit aceita um programa que um
commit seguinte corrige.

#### O que a revisão mudou

Dois revisores leram a primeira versão, um contra o CPython e um contra o
código. Da semântica vieram a busca no `sys.modules`, a quinta forma do
`AttributeError`, a regra do ponto no nome, as sugestões, a carga de
todos os submódulos antes da ligação, a anotação avaliada no `def`, as
duas origens e as recusas de `__init__`, de `.pyi` e dos nomes que o
CPython já tem. Do código vieram as declarações em fases, a `Unit` no
`Declared`, o local escondido, o intrínseco do nome qualificado, o
pacote pai no engine e a ordem dos commits. A repetição do corpo no
traceback apareceu ao conferir as sugestões.

A segunda rodada leu a versão reescrita. Dela vieram o teste da
representação num ciclo, o `satisfies` com dois modelos, a flag do
`Protocol`, os apelidos de tipo, a ordem e a hora das sugestões, as
recusas dos nomes privados, dos dunders e dos submódulos com nome de
builtin, e a lista maior de nomes de módulo recusados. A função
redefinida e o nome de duas origens, que a versão anterior aceitava,
passaram a ser recusados no `from`.

#### O que a implementação mudou

O `m.f()` de uma função com mais de um `def` usa o último que rodou,
desde que todos tenham os mesmos tipos, e é recusado quando os tipos são
diferentes. O checker só vê o último `def` do arquivo, e num ciclo a
chamada pode achar outro. Uma variável de `m` com valores de duas
representações, como `xs = [1]` e depois `xs = ['a']`, também é recusada
em `m.xs` e no `from m import xs`. A anotação `m.C` de um campo de um
`NamedTuple`, que o plano recusava, é aceita. Ela continua recusada num
`Protocol` e num `TypedDict`.

A mudança do `satisfies` no fork do ruff ficou num commit depois do 18,
`compiler: accept a class and a Protocol of two modules`. Antes do commit
19, o `read_check` passou a devolver também o `Binding` do nome, e assim
um import dá a flag dele num lugar só.

O `from m import x` de uma variável no topo de um módulo copia o valor, e
o teste da representação num ciclo fica na leitura. Dentro de uma função,
o nome é um local comum e o teste fica no import. Por isso o
`from m import x` num `try`, com `x = 7` no `except ImportError`, vale
numa função, e no topo do módulo é recusado.

O nome completo de um import relativo vem do
`ModuleName::from_import_statement` do checker, e não do
`from_identifier_parts`. São recusados `from .m import *` e, em
`p/__init__.py`, o `from .circle import circle`, que liga o nome do
submódulo à função dele. O checker rejeita antes um import relativo fora
de um pacote ou com pontos demais.

A captura de um módulo ou de um apelido local por uma função interna, por
um `lambda` ou por um gerador, que o plano recusava, é aceita. A função
interna captura a flag, e a captura guarda o que o nome significa. O
`attr_ranges` não mudou, porque o CPython só olha os imports do módulo
para escolher o intervalo de uma chamada.

Numa função, o compilador recusa também um import que liga um parâmetro
ou `self`, e um nome que um import liga a um módulo, uma função, uma
classe ou um tipo e que outro statement também liga. O `m = None` num
`except ImportError` é um caso. Um exemplo de doctest não importa um nome
que o módulo testado já tem.

O programa para com um `Limit` em dois casos. Um é o segundo import de um
módulo cujo corpo lançou. O outro é a leitura de uma variável de um
módulo com um valor de outro tipo que o do checker. Isso acontece num
ciclo de imports e, sem ciclo, quando uma função muda a variável depois
do teste, como em `if m.g is not None: m.reset(); m.g.upper()`. Num
arquivo só, a leitura de um global assim é recusada. A divergência do corpo que o CPython roda de novo, no
traceback de um `ImportError`, tem um teste próprio.

Vários problemas antigos apareceram no caminho e ganharam commits
próprios:

- uma variável de compreensão não escondia uma classe de mesmo nome;
- o `del` de um global que um `NameError` sugere parava o compilador com
  um pânico;
- um argumento com `__index__` rodava antes da leitura da função chamada;
- a chamada, dentro de uma função, de uma função com `*args` lançava
  `NameError` mesmo depois do `def`;
- o `except (ValueError, A)`, o `raise A` e um apelido de um builtin não
  lançavam o `NameError` de um nome sem valor;
- uma anotação num `Protocol` não podia citar uma classe acima dele;
- as anotações de um `def` interno não liam os nomes;
- a sugestão de um `NameError` numa função com `*args` tomava um local
  por um parâmetro.

O nível 0 continua com 32626, 33695 e 15955 bytes. O corpus passou de
2151191 para 2246762 bytes, e a diferença é o `ok_package_imports.py`,
que entrou com 95571. O mesmo programa num arquivo só tem 77335. Dos
18 KB a mais, cerca de 8,6 são os textos dos erros de import, 6,3 as
linhas do traceback e 2,4 o código, e com gzip a diferença é de 1,3 KB.

O `/simplify` da rodada passou as linhas ASCII do traceback para um byte
por caractere e juntou as posições iguais do código. O nível 0 ficou com
31825, 32984 e 15526 bytes, e o corpus com 1722170.

### As funções com `yield`

O item compila a função com `yield`, o `yield from`, o `return` num
gerador e a expressão geradora como valor. O desenho parte da seção
"Geradores, para o fim" e troca a máquina de estados plana por uma
reentrada estruturada.

O pygments 2.20 tem 195 funções geradoras, com 502 `yield` e 77 `yield
from`. Todos são comandos, e nenhum usa o valor. Nenhum está num `with`
nem num `try` com `finally`. São 15 no corpo de um `try`, 2 num `except`
e 1 no `else` de um `try`. Os 19 `return` não têm valor. Nenhum gerador recebe
`send`, `throw` ou `close`, e o `lines.send` de `sql.py` é o método de
uma classe de lá.

#### O objeto

O módulo `iterators.py` ganha uma classe só, `Generator[T](Iter[T])`,
para todas as funções geradoras. Uma classe por função daria 195 braços
ao despacho do `next()` no pygments. Os campos são estes:

- `resume`, a função que roda o corpo até o próximo `yield`, um
  `Callable[[Iter[T]], bool]`, cujo corpo converte o parâmetro para
  `Generator`. Um campo com o tipo da própria classe num `Callable` faz o
  `prelude_class_of` chamar a si mesmo sem fim;
- `state`, que é 0 antes do começo, `k` no `yield` de número `k`, -1 no
  fim e -2 enquanto o corpo roda;
- `item`, o valor do último `yield`, que o `next()` tira do objeto;
- `result`, o valor do `return`, como um valor uniforme;
- `frame`, a struct dos locais, um `object` que só o emissor lê;
- `delegated`, que um `yield from` liga, como diz a seção dele;
- `name`, o nome qualificado, para `<generator object o.<locals>.i at
  0x...>`. O `type_name` é `generator`, também na expressão geradora.

O `Program` guarda o id da classe e os campos que o emissor usa, como o
`raising` faz com as exceções.

O `next()` trata os três casos. Com `state` -1 ele dá `False`, e com -2
ele lança `ValueError: generator already executing`. Nos outros ele
chama `resume` dentro de um `try`. Uma exceção põe `state` em -1 e
segue, e um `StopIteration` vira o `RuntimeError: generator raised
StopIteration`, com ele como causa. O `try` fica fora do quadro do
gerador, e assim o traceback do `RuntimeError` não tem esse quadro, como
no CPython. O `__next__` lança `StopIteration(result)` no primeiro fim e
`StopIteration()` nos seguintes. Quem vê o fim tira o `result` do
objeto, e depois de um `list(a)` o `next(a)` lança `StopIteration()`. Um
`result` que é uma tupla é um argumento só, e `None` não é argumento.

#### A função

A função geradora vira duas. A primeira tem os parâmetros e o tipo do
`def`, e só cria o objeto. As chamadas, os métodos, os defaults, os
decoradores aceitos e a função como valor continuam iguais, porque para
eles ela é uma função comum que devolve um `Iterator[T]`. A segunda é o
corpo, o código de uma closure que captura o valor de cada parâmetro e
as células de fora. O corpo começa por copiar os parâmetros capturados
para as variáveis dele, e um parâmetro numa célula ganha a célula ali.

O local 0 do corpo é o gerador, e os parâmetros copiados vêm depois
dele. A cópia de uma função com `*args` lê cada item pelo número do
parâmetro, em `items`, em `rest_tuple` e no `for_items`, e essas
leituras passam por uma tabela do `Scope`. O corpo devolve `bool`, e o
`def_body` não exige dele um `return` no fim. A AST decide se a função é
um gerador, porque `return; yield` e `if False: yield` também fazem um.

O corpo tem o quadro com o nome do `def` no traceback e conta na
profundidade a cada retomada. No CPython, `r(998)` é o limite do `yield
from` recursivo, do `for` recursivo e da chamada comum. O
`RecursionError` da criação termina na linha de quem chama, sem o quadro
do gerador. O da retomada sai antes da descida, e assim um `except
RecursionError` em volta do `yield` não roda, e o gerador termina.

#### A reentrada

A IR ganha o `Stmt::Yield(Expr)`. O emissor numera os `yield` do corpo e
sabe quais números estão dentro de cada comando. Na retomada, o estado
vai para um local `resume`, e cada sequência de comandos pula para o
comando que contém o número:

- uma lista de comandos abre um bloco por comando com `yield` e escolhe
  o bloco com um `br_table`;
- o `If` e o `Switch` escolhem o braço pelo número, sem avaliar o teste;
- o `While` e o `ForRange` entram pelo começo do laço e pulam o teste. O
  `ForRange` pula também o `start`, o `stop`, o `step` e o teste do zero.
  Um `yield` no `else` do laço pula o laço;
- o `Try` e o `Bound` abrem o `try_table` de novo e descem no corpo. Um
  `yield` no handler pula o corpo e entra num bloco que começa depois do
  `catch`, com a exceção no local salvo. Um no `else` sai do
  `try_table` antes.

Os locais voltam da struct no ponto do `yield`, que é quem sabe a lista,
e a entrada num handler não toca no global da exceção tratada antes
disso. No `yield`, `resume` volta a 0 e o corpo segue como numa função
comum. Um comando sem `yield` dentro não muda. O `break`, o `continue`,
o `return` e os `Exit` ficam como estão, porque os blocos do wasm são os
mesmos. A máquina plana do regenerator teria de refazer o `try`, o
`Bound` e as saídas sobre estados.

O `yield` não é uma saída. Ele guarda o item e os locais, põe o número
em `state`, devolve a profundidade e retorna `True`, sem rodar os
`Exit`. Um `yield` é sempre um comando, e assim a pilha de operandos do
wasm está vazia nele.

#### Os locais

Os locais que um `yield` guarda saem do `FuncState`, que é quem os cria:
todos os `local` criados até ali e os `temp` em uso. Um `temp` livre não
tem valor vivo. Isso cobre as variáveis da IR, as flags, as células, o
contador do `ForRange` e as exceções dos handlers, sem uma análise.
Ficam de fora:

- o local do site e o do objeto;
- o `value` de uma variável numa célula, que só o começo da função lê.
  As células nascem só no estado 0;
- o `top` do `OpenTry`, a pilha dos `repr` que rodam. Cada reentrada a lê
  de novo do global. Um gerador que entra num `try` durante um
  `__repr__`, e lança depois dele, poria a pilha velha de volta, e o
  `print` seguinte escreveria `[...]` para uma lista comum.

Todo `hold` da lowering cria uma variável da IR, e uma função grande
pode passar de 100 locais. O commit 5 mede o `get_tokens_unprocessed` do
`RegexLexer` do pygments, adaptado aos tipos. Se ele ficar mais lento
que o CPython, sai da struct a variável escondida que só um comando sem
`yield` usa.

A struct dos locais é um tipo por função, com todo campo mutável e toda
referência aceitando null. O `ModuleState` passa a guardar os tipos numa
lista, que o `finish` escreve, e assim reserva o índice do tipo antes do
corpo e o define no fim. Um tipo fora de um grupo `rec` só pode citar
tipos anteriores, e um assert confere isso. O primeiro `yield` cria a
struct, e os seguintes a reusam. O fim do gerador solta a struct, e os
objetos que ela aponta.

#### A exceção tratada

No CPython, um gerador fora de um `except` vê a exceção que quem o
retomou trata, e dentro de um `except` vê a dele. O CPython 3.13 dá este
resultado a um `try` que começou sob um `ValueError` de fora e terminou
sem ele:

```python
def g():
    try:
        yield 1
        raise KeyError("k")
    except KeyError:
        pass
    print(sys.exception())    # None, e não o ValueError do primeiro next
```

O `try_` do emissor guarda a exceção tratada no começo do `try` e a
restaura na saída, o que daria o `ValueError`. Num `Stmt::Try` com um
`yield` dentro, a saída restaura outra coisa, que a posição do `try`
decide. Um `Try` ou um `Finally` sem `yield` dentro não para no meio e
continua com o valor do começo dele, o que cobre um `try` na limpeza de
um `finally`. Dentro de um handler é a exceção desse handler, e fora é o
local `outer`. Cada retomada lê o global da exceção tratada para `outer`
e, com o `yield` dentro de um handler, põe nele a exceção do handler.
Cada `yield` põe `outer` de volta no global.

#### O `yield from` e o `return`

O `yield from e` como comando vira o laço que o `for` sobre `e` faz, com
um `yield` de cada item e com o site do `yield from`. As duas formas
diferem quando o gerador de fora é abandonado, porque o CPython fecha o
iterador de dentro:

```python
def wrap(it: Iterator[int]) -> Iterator[int]:
    yield from it

g = src()                  # dá 1, 2 e 3
for x in wrap(g):
    break
print(list(g))             # [], e [2, 3] com um for no lugar do yield from
```

O compilador não sabe se o gerador de fora morreu. Por isso o `yield
from` liga o `delegated` do gerador de dentro e o avança por um método
próprio. O `next()` de qualquer outro sobre um gerador com `delegated`
ligado e ainda não terminado para o programa com o erro de limite, e um
segundo `yield from` sobre ele também. Uma recusa estática perderia os
`yield from tokens` do pygments.

O CPython também chama o `close` de um iterador do programa. O
compilador recusa o `yield from` quando o iterador pode ser de uma
classe do programa com `__next__` e com um atributo `close` ou um
`__getattr__`. Um operando de tipo `Iterator`, `Iterable` ou `Protocol`
pode ser de qualquer uma delas.

O `x = yield from g()` tira o `result` do gerador no fim. O checker
aceita o valor quando o tipo de `g()` é `Generator[Y, S, R]`. Um gerador
que já tinha terminado dá `None`, e com um `R` sem `None` o programa
para com o erro de limite. Um `StopIteration` de outro iterador também
pode trazer um valor, e por isso o compilador só aceita o valor sobre um
`Generator`.

O `Generator[Y, S, R]` do `typing` vira um `Kind` novo dos tipos
estruturais, que só a classe `Generator[T]` satisfaz. Ele passa onde um
`Iterator` ou um `Iterable` passa.

#### A expressão geradora

A expressão geradora como valor usa a mesma classe. O corpo é uma função
`<genexpr>` que captura em `.0` o iterador do primeiro iterável, que o
código em volta cria na hora, como o `GET_ITER` do CPython 3.13. Um nome
de uma função em volta vai pela célula, como num `lambda`.

Um nome de uma compreensão em volta não tem célula hoje. Um
`Stmt::NewCell` dá uma célula nova à variável no começo de cada
compreensão, e a expressão geradora e o `lambda` passam a capturá-la. No
topo do módulo essa variável é um global escondido, que também ganha a
célula, e o `Captured` ganha uma forma para ela. Sem isso, `[sum(x * y
for y in ys) for x in xs]` no topo deixaria de compilar.

O consumidor que recebe a expressão geradora na hora passa a receber o
gerador, e o `Consume`, a cópia dos nomes, as partes do primeiro
iterável na tabela `substitutes`, que tem outros usos e fica, e as
recusas de `set.rs`, de `math.rs` e do `any` de objetos saem. O commit
mede o `sum`, o `any` e o `join` sobre 10^7 itens, e um milhão de `sum`
de três itens, no V8 e no CPython. Se um deles ficar mais lento que o
CPython, o caminho de hoje fica para os tipos que ele já aceita, e só as
recusas passam ao gerador.

#### O que fica recusado

O CPython lança um `GeneratorExit` no `yield` parado quando libera um
gerador abandonado, e o WasmGC não avisa quando um objeto morre. O
compilador recusa o `yield` e o `yield from` onde isso rodaria código do
programa:

- em qualquer parte de um `try` com `finally`, e dentro de um `with`;
- no corpo de um `try` com `except:`, `except BaseException` ou `except
  GeneratorExit`;
- no corpo de um `try` com um `except` cuja classe não seja um builtin
  ou uma classe do programa cujo nome só o `class` ou o `import` liga. A
  busca do handler avalia a expressão, e um nome sem valor escreve
  `Exception ignored in`. O `yield` testa a flag da classe do programa e
  para com o erro de limite quando ela não tem valor;
- no handler de um `except E as e` com `e` global, `nonlocal` ou capturado
  por outra função, porque o CPython apaga o `e`.

As regras olham cada classe de uma tupla de classes. O `else` e os
handlers de um `try` estão fora do corpo dele, e o `yield` ali só olha
os `try` de fora.

Ficam fora do item, com um diagnóstico:

- `send`, `throw` e `close`, e o `yield` como valor, que sem o `send`
  sempre dá `None`;
- os atributos `gi_*`, e o `isinstance` com `Generator`;
- `async`, e o `yield` num `lambda`;
- o `contextlib`, que o checker não deixa importar.

#### As medidas

A sondagem tem um gerador com dois laços, escrito em WAT na forma deste
plano, e um laço que soma os itens, no V8 15.0. O CPython 3.13 leva 26,7
ns por item.

| Locais a mais | sem `try` no `next` | com `try` no `next` |
|---|---|---|
| 0 | 3,2 ns | 4,3 ns |
| 10 | 6,4 ns | 7,5 ns |
| 40 | 15,6 ns | 16,0 ns |

O `try` no `next` custa cerca de 1 ns. Guardar todos os locais fica
abaixo do CPython até nos 40, e o item não faz análise de vida. O commit
5 repete a medida com o código do compilador. O portão de tamanho é o de
sempre, sobre 31825, 32984 e 15526 bytes no nível 0 e 1722170 no corpus.

#### Os testes

Os testes vão em `compiler/tests/run/generators.rs`, contra o CPython:

- um `yield` em cada comando composto, no `else` do laço e do `try`, e em
  dois níveis de cada par de comandos, por um gerador de programas que
  compara a saída com o CPython;
- `break`, `continue` e `return` depois de uma retomada, em laços
  aninhados e dentro de um `try`;
- um parâmetro reatribuído, um numa célula, uma variável com flag, um
  `del`, um `def` interno e um `nonlocal` dentro do gerador;
- um item `int`, `float`, `bool`, `None`, tupla, união e objeto;
- dois objetos da mesma função ao mesmo tempo, e um gerador recursivo no
  limite de 998 e além;
- a exceção tratada nos três casos da sondagem, com o contexto impresso;
- um gerador que lança, um terminado, um que chama `next` em si mesmo, e
  a PEP 479, com os tracebacks;
- `return` com valor, com tupla e com `None`, no primeiro fim e no
  segundo;
- um método gerador, um `__iter__` gerador, um override, um gerador num
  `Protocol` e num módulo importado;
- `zip`, `enumerate`, `map`, `in`, `*xs`, o desempacotamento e o `join`
  sobre geradores, e um `for` com `break` que continua depois;
- um `yield` que nunca roda, e o `result` depois de um `list`;
- o gerador de dentro de um `yield from` abandonado, que para, e depois de
  um `yield from` que terminou;
- um `try` na limpeza de um `finally` depois de um `yield`, com o contexto
  impresso, e um `try` aberto durante um `__repr__`;
- `xs += g()` e `xs.extend(g())` com um gerador que lê `len(xs)`;
- a expressão geradora guardada, com um nome que muda depois, e numa
  compreensão;
- cada recusa.

#### Os commits

1. `compiler: extend a list by += with any iterable`. Hoje `xs +=
   range(3)` e `xs += map(f, ys)` lançam um `TypeError` que o CPython não
   lança. O `extend` ganha os mesmos tipos, item por item.
2. `compiler: reserve the index of a type of the module`.
3. `compiler: lower a function with yield`, com o `Stmt::Yield`, a
   `Generator[T]`, as listas de comandos, o `If`, o `Switch` e os laços. O
   `yield` em qualquer parte de um `try` ou de um `with`, o `yield from` e
   o `return` com valor continuam recusados.
4. `compiler: lower yield in a try`, com `outer`, o `top` do `OpenTry` e
   as recusas do `GeneratorExit`.
5. `compiler: test yield in every pair of statements`, com as medidas.
6. `compiler: lower yield from`, com o `delegated` e a recusa do `close`.
7. `compiler: lower a return with a value in a generator`, com o `Kind`
   do `Generator` e o `x = yield from g()`.
8. `compiler: give a comprehension variable a new cell`.
9. `compiler: lower a generator expression as a value`.
10. `compiler: give the consumers the generator`, conforme a medida.
11. `docs: record what the implementation of yield changed`.

#### O que a revisão mudou

Dois revisores leram a primeira versão, um contra o CPython e um contra
o código. Da semântica vieram o `delegated`, a recusa do `close`, a do
`e` que outro código vê, o teste da flag da classe do `except`, o
`result` que sai com o fim, o `yield` que nunca roda e o `xs +=
range(3)`, que já diverge hoje. Do código vieram o tipo do `resume`, o
`top` do `OpenTry`, a célula de um global escondido, os números dos
parâmetros no corpo, o que a struct não guarda e o que o commit 3
recusa. Os dois acharam que a regra do `outer` só vale para um `try` com
`yield` dentro.

#### O que a implementação mudou

O gerador é um parâmetro implícito do corpo no wasm, e não o local 0 da
IR. Os parâmetros do `def` guardam os números deles, e a tabela do
`Scope` não existe.

Guardar todos os locais em cada `yield` é quadrático, e um módulo com
1500 `yield` passou do limite do wasm. O passo `live.rs` escolhe as
variáveis da IR que cada `yield` guarda. Um parâmetro e uma variável com
nome ou com flag vão em todos, e uma variável escondida só vai num
`yield` entre os usos dela.

O `result` fica em `ResultGenerator[T]`, uma subclasse para as funções
cujo `return` tem valor. O `Generator[Y, S, R]` do `typing` não ganhou
um `Kind`, e vai pelo do `Iterator`. O valor de um `yield from` só vale
numa atribuição, com ou sem anotação, e num `return`. Ele é recusado
sobre uma união e sobre uma classe com um `__iter__` gerador.

O `yield from` usa o `next()` comum, sem um método próprio. O
`delegated` do gerador de dentro só fica ligado enquanto o de fora está
parado no `yield from`.

O CPython 3.13.5 chama `iter` duas vezes em cada laço de uma compreensão
e de uma expressão geradora, no iterável e no iterador. Um iterador do
programa mostra a segunda chamada, e o compilador a faz também. Uma
compreensão sobre um iterador cujo `__iter__` dá outros itens é
recusada.

O `.0` da expressão geradora é um parâmetro da função que cria o
gerador. O checker dá a um nome de fora o tipo que ele tem na expressão,
e a leitura de um valor de outro tipo para o programa com o erro de
limite.

Todos os consumidores recebem o gerador, também o `join`, que é mais
lento que o CPython nos dois caminhos. Dois caminhos custariam mais que
os 0,05 s de diferença, e o antigo tinha cinco divergências.

O coletor `copying`, o padrão do wasmtime 48, deu um resultado errado
num programa dos testes em que o V8 e os outros coletores deram o do
CPython. A CLI e os testes passam `-C collector=drc -O opt-level=0`. O
`drc` conta referências e não libera um ciclo. Um programa que solta mais
ciclos do que a memória comporta termina em `MemoryError` na CLI, e o V8
não tem esse limite.

Além do que o plano recusa, ficam recusados:

- a expressão geradora num doctest e no corpo de uma classe, e o `:=`
  dentro de uma;
- a união de dois iteradores e o `set` de geradores;
- `a, b = g()`, `x in g()` e `type(g())`;
- o `for`, o `list` e o `next` sobre um gerador de `None`;
- um laço sobre `''` ou `()` literal numa expressão geradora.

O checker recusa o `yield` numa função anotada com `-> Iterable[T]` ou
`-> object`, e uma lista, um `set` ou um `dict` literal de expressões
geradoras sem anotação.

Estes problemas antigos ganharam commits próprios:

- um `except` cuja classe não tem valor trocava o erro de limite por um
  `NameError`, e o programa seguia com um resultado errado;
- um `lambda` lia uma variável com o tipo de um teste anterior, mesmo
  depois de ela mudar;
- a busca das capturas pulava os defaults de um `lambda`;
- `dict(x)` de um objeto com `keys` usava o `__iter__` dele, e agora é
  recusado;
- `dict` e `update` recusavam um `Iterator` de pares num programa com um
  `dict`.

A tabela tem o tempo total do processo, em segundos. O caminho antigo é o
da expressão geradora antes do commit 10.

| Caso | V8 | caminho antigo | CPython 3.13 |
|---|---:|---:|---:|
| 10^7 itens, sem locais a mais | 0,16 | | 0,53 |
| 10^7 itens, 10 locais a mais | 0,21 | | 0,60 |
| 10^7 itens, 40 locais a mais | 0,35 | | 0,59 |
| 10^7 itens, com um `try` | 0,21 | | 0,57 |
| o lexer do pygments, adaptado | 0,13 | | 0,25 |
| três `yield from` em cadeia, 3 × 10^6 itens | 0,10 | | 0,19 |
| `sum` de 10^7 itens | 0,12 | 0,26 | 0,21 |
| `any` de 10^7 itens | 0,11 | 0,03 | 0,18 |
| `join` de 10^7 itens | 0,49 | 0,44 | 0,23 |
| 10^6 `sum` de três itens | 0,05 | 0,07 | 0,17 |

O nível 0 e o corpus ficaram com o mesmo tamanho, mas nenhum arquivo do
corpus tem uma expressão geradora num consumidor. Os quatro programas
medidos com uma cresceram de 6 a 13 KB. O do `any` passou de 16,7 para
29,3 KB, o do `sum` de 38,6 para 46,5, o do `join` de 37,2 para 48,5, e o
dos `sum` curtos de 39,3 para 44,9.

### O pygments

O alvo é o `pygmentize` do porte (`../pygments`, branch `spython`)
compilado, com a mesma saída que no CPython. O item junta as recusas que
o porte encontra, a escala de um programa com 227 arquivos de lexers, o
`re` e a entrada e saída.

#### A medida

A medida é de 8/dez/2026, sobre `cc493c22` e o porte em `656224e0`. O
compilador ganhou um remendo temporário que anota cada recusa e segue, o
`regex.py` virou um módulo de mentira, e os `__init__.py` de `styles`,
`formatters` e `lexers` ficaram vazios. Um protótipo lia os nomes da
classe no corpo dela. Assim 226 dos 227 arquivos passaram da tradução, e
sobraram estas recusas:

| Recusa | Lugares |
|---|---|
| leitura de um nome da própria classe no corpo | 138 classes |
| função que termina sem `return` | 52 |
| campo que pode ficar sem valor, com nome parecido com outro | 36 |
| comando no corpo da classe | 29 |
| `self` como parâmetro de um `staticmethod` | 13 arquivos |
| expressão geradora no corpo da classe | 8 |
| `isinstance(x, tuple)` e união com tupla | 11 |
| literal com U+FFFD ou surrogate | 5 |

As outras aparecem uma ou duas vezes: `pygments.filter` como submódulo,
`format` como função do módulo, `__copy__`, `__deepcopy__` e
`__reduce__`, `in` num `Iterable`, `setdefault` com uma classe como
chave, `int()` de `str | int`, `LiteralString`, um item com `*` em
`chapel.py`, o `repr` de uma união com função, uma classe dentro de uma
função e o campo `_state` de `robotframework.py`.

O módulo só com o lexer de Python tem 2,6 MB, e 362 KB com gzip. O
módulo com todos tem 75 MB:

- 40 MB são seis funções de 6,7 MB, as da ordem entre dois valores
  uniformes. Elas têm um braço para cada par de classes de tupla. O V8
  recusa uma função acima de 7,6 MB;
- 11 MB são o texto dos tracebacks, porque cada site guarda o caminho e
  a linha inteiros;
- são 84.459 segmentos de dados, quase todos de um `str`. O V8 recusa um
  módulo com mais de 100 mil;
- há 523 literais de tupla com mais de 16 itens, e a maior tem 2.588.
  Cada forma vira uma classe com um campo por item, e o `==` dela
  estoura a pilha do compilador;
- são 113.556 globais, 84.415 deles de literais de `str`. O Cranelift
  entra em pânico com `MemFlagsSetOverflow` por volta de 65 mil.

Sem as seis funções, o módulo tem 35,3 MB, com 16,6 MB de código. O V8
leva de 0,18 a 0,21 s até a primeira classe, e 0,1 s disso é a criação dos
literais. O `pygmentize` inteiro leva de 0,13 a 0,15 s no CPython.

#### O corpo da classe

O corpo de uma classe sem decorador passa a ser um escopo em que os nomes
atribuídos são atributos da classe, guardados nos globais que eles já
têm.

- Um nome que sempre tem valor naquele ponto lê o global do atributo. Um
  que ainda não tem lê o nome do módulo, e depois o do builtin, como o
  `LOAD_NAME`. Um nome que pode ter ou não é recusado.
- Um atributo que o corpo atribui mais de uma vez tem a `Rep` da união
  dos valores. Hoje o `class_attributes` guarda só a da primeira.
- Os comandos aceitos são o `for`, o `if`, o `assert`, o `del`, o `+=`, a
  atribuição a um item ou a uma fatia, a expressão e a string soltas. Os
  outros continuam recusados, porque o `import`, a classe aninhada, o
  `with`, o `except` e o `global` ligam nomes de outras formas.
- Um atributo que pode terminar o corpo sem valor, como o alvo de um
  `for` ou o nome de um `del`, é marcado com `flagged`, e a leitura segue
  para a base. O `check_missing_attribute` passa a aceitar um atributo sem
  anotação.
- A compreensão de lista, o `lambda`, o `def` e a expressão geradora não
  leem os nomes da classe. Só o primeiro iterável é avaliado no corpo. A
  compreensão de lista roda no quadro da classe, e o `NameError` dela
  sugere os nomes da classe. A expressão geradora tem o seu quadro e não
  os sugere.
- Um `Enum`, um `NamedTuple` e uma dataclass ficam como estão. No corpo
  de um `Enum`, o nome dá o valor cru e não o membro, e numa dataclass ele
  pode dar o objeto do `field(...)`. O porte não usa nenhum dos três.

Todas as funções que o porte lê no corpo são `staticmethod`. No corpo, o
nome dá o objeto `staticmethod`, e `C.f is C.tokens[0]` é `False` no
CPython. A leitura como valor dá uma função com identidade própria,
guardada num global, e a chamada vai direto à função. A leitura é recusada
quando o valor vira direto um atributo, como em `g = f`, porque aí `C.g is
C.f` é `True`. Um método comum lido no corpo continua recusado.

Antes disso vem a correção de uma divergência de hoje. Uma função
guardada num atributo da classe e lida por um objeto, como `C().g`, vira
um método ligado no CPython, e o compilador dá a função. A leitura por um
objeto passa a ser recusada quando o tipo do atributo é uma função, e para
com o `Limit` quando o valor uniforme tem uma.

#### As funções

Uma função com `None` no tipo do resultado devolve `None` quando chega
ao fim. Um `assert` com uma constante falsa termina o caminho, como um
`raise`.

#### As tuplas

A ordem entre dois valores uniformes, no `sequence_order`, normaliza cada
lado uma vez para a tupla de itens uniformes e compara as duas. O código
fica linear no número de classes. O `==` já é linear e não muda.

Uma tupla de tipo fixo com mais de 16 itens passa a usar a representação
de `tuple[T, ...]`, com `T` a união dos tipos dos itens. O índice constante
converte o item lido para o tipo que o checker dá. Um `NamedTuple` mantém
os seus campos, e atribuir um de mais de 16 campos a uma tupla passa a ser
recusado. Os testes cobrem os resultados que cruzam o limite, como `t +
(1,)`, `t[2:4]`, `a, b, *c = t` e a chamada com 20 `*args`.

`isinstance(x, tuple)` testa se a classe é a de uma tupla. O valor
continua uniforme, e o código não escolhe um membro entre as tuplas, porque
uma `tuple[bool]` também passa por `tuple[int]`. O `len`, o `x[i]`, a
fatia, o `for` e o desempacotamento leem a tupla de itens uniformes, e o
item ganha o tipo que o checker dá ali, com o `Limit` se ele não confere.
Numa união de lista e tupla, como a de `util.py:127`, a tupla é um braço
ao lado dos outros. Um item com o tipo `Unknown` é recusado. Ele aparece
quando a união tem uma classe que pode ter uma subclasse de `tuple`, e o
porte evita isso com `@final` em `Include`, `Default` e `_Inherit`.

#### Os nomes

- Um submódulo com o nome de um builtin, como `pygments.filter`, só é
  recusado quando o código do pacote lê esse nome.
- Uma função que lê um nome do módulo que também é um builtin, como
  `format`, lê o do módulo. Se ele ainda não tem valor, o programa para
  com o `Limit`.
- Um parâmetro `self` de uma classe comum do programa usa, na dica do
  `NameError`, a mesma busca do `self` de um método. Uma união, uma classe
  do prelude, uma tupla e um `Enum` continuam recusados.
- A dica do `AttributeError` de um campo sem valor vira uma função,
  chamada na hora do traceback, como a do `NameError`. Ela olha, na
  ordem do `dir()`, os campos que têm valor, os métodos e os atributos da
  classe. Um nome com `_` no começo só entra quando o `self` do quadro é o
  próprio objeto. Um atributo lido pela classe usa a mesma função.

#### Os itens pequenos

- O `__copy__`, o `__deepcopy__` e o `__reduce__` são métodos comuns,
  porque nada no programa os chama.
- O `repr` de um valor uniforme que tem uma função para com o `Limit`. O
  de uma função com tipo exato continua recusado.
- O `LiteralString` é um `str`.
- Um literal com U+FFFD é aceito, e o fonte diz se ele veio de um
  surrogate. O surrogate continua recusado, porque o checker também o lê
  como U+FFFD e acha que `'\ud800' == '\udc00'`. O único do porte é o
  `unistring.Cs`, que nenhum lexer usa, e ele sai.
- As anotações seguem o CPython 3.14, que não as avalia no `def`, na
  atribuição nem no `class`. O porte exige o 3.14 e cita uma classe antes
  dela, e o interpretador e o checker já seguem a PEP 649. Por isso o
  `from __future__ import annotations` não entra. O 3.13.5 continua a
  referência do resto, e os testes das anotações e do `pygmentize`
  comparam com o 3.14.
- O decorador do dataclass avalia as anotações depois do corpo, e um nome
  sem valor não o atrapalha. Um `ClassVar`, `InitVar` ou `KW_ONLY`
  importado depois da classe vira um campo no CPython, e o compilador
  recusa, como recusa `ClassVar[map[int]]` e `ClassVar[int | 'B']`. Um
  `ClassVar[m.C]` em que `m` ainda não tem a classe para com o limite.

#### O texto do módulo

Os literais de `str` vão para um segmento só, com uma tabela de tamanhos,
e um laço no começo do programa cria todos num array. Não há mais um
global por literal, o que resolve o pânico do Cranelift. Um teste com 84
mil literais no V8 caiu de 57 para 16 ms. Um literal em Latin-1 ocupa um
byte por caractere, e o laço o alarga, o que tira 4 MB.

O site guarda números no lugar do texto: o arquivo, a função e uma lista
de linhas do fonte com os trechos de `~` e de `^`. O texto do traceback é
montado quando ele é escrito. São 56 mil quadros sobre 22 mil linhas
diferentes, que ocupam 1,1 MB.

#### As recusas da medida do passo 19

A medida do passo 19 compilou o porte inteiro, com o `regex.py` de
mentira, e achou seis recusas que os outros passos não cobrem:

- Uma variável do módulo que recebe uma tupla fixa e depois
  `tuple[str, ...]`, como o `PSEUDO_TYPES` de `_postgres_builtins.py`.
  A variável fica com `tuple[str, ...]`, e a tupla fixa é convertida.
- O `setdefault` de um `dict` com uma classe como chave, em `lexer.py`,
  como o `get` e o `d[k] = v` já aceitam.
- Um `for` com `else` e sem `break` em que o `else` sempre retorna, em
  `modula2.py`. O `for` termina onde o `else` termina, então a função não
  chega ao fim sem `return`.
- Uma subclasse que troca, por uma tupla fixa, um atributo que a base
  declara `tuple[X, ...]`, em `robotframework.py`. O atributo fica com o
  tipo da base, e a tupla fixa é convertida.
- O `int()` de um `str | int`, em `util.py`, com um braço para cada tipo.
- O `in` num `Iterable`, em `util.py`. Como no CPython, um valor sem
  `__contains__` é percorrido pelo iterador, que pode se esgotar.

#### O `re`

O programa escreve `import re`, no nível 5 e só com o backend `wasmgc`. O
RustPython e a página continuam recusando o módulo. O engine ganha um
`re.pyi` próprio, porque o `Match.group` do typeshed dá `str | Any`. O
`Match` e o `Pattern` dele são genéricos, porque o `typing.pyi` os importa.
Ele só entra quando o programa não tem um `re.py` seu. O
`pygments/regex.py` vira um módulo comum, que importa do `re` e define o
`group`, e o `regex.pyi` sai.

A compilação do padrão é o `_parser.py` e o `_compiler.py` do CPython
3.13, tipados, no prelude. Assim um padrão montado durante a execução
funciona, e não há tabela gerada antes. Os códigos são as palavras de 32
bits do CPython, num `Array[I32]`. Nenhum programa alcança a compilação
antes do `import re`. Um teste do passo 21 roda o `re_compiler.py` no
CPython, com um módulo que faz o papel dos intrínsecos, e compara as
palavras com as do `_compiler._code` para os mesmos padrões do fuzz do
22. O resto do teste vem pelo resultado dos `match`, nos passos 22 e 23.
O usuário decidiu as duas coisas em 9/dez.

O motor também fica no prelude, em Python. Ele é o `sre_lib.h` do CPython
3.13 traduzido para um `re_engine.py`, com a mesma pilha explícita de
contextos, e lê o texto pelo `code_point`. O usuário escolheu esse caminho
em 9/dez, depois de uma medida com um protótipo. O protótipo tinha as 23
operações que o lexer de Python do pygments usa e rodou os códigos do
CPython para os 435 padrões do lexer. O lexer simulado sobre o `typing.py`,
4 vezes, fez 2,87 milhões de `match` em 0,059 s no V8, contra 0,32 s no
CPython, com o mesmo resultado. O protótipo era recursivo e estourou a
pilha do V8 numa string longa do `argparse.py`. Por isso a pilha
explícita é obrigatória. O prelude só é compilado quando um programa o
usa, então a medida do motor no V8 e as recusas do `re_engine.py` vêm no
passo 23, com o `import re`. O `re_engine.py` lê os números das operações
do `re_constants.py`, e por isso vem depois do 21.

O motor faz as contas no `I32`, um inteiro de 32 bits do prelude sem a
conferência dos 31 bits do `int`. O protótipo mediu o motor com essa
aritmética. A seção "Os inteiros de máquina", abaixo, descreve o `I32` e
o `I64`.

Uma palavra de código com o bit 31 ligado é negativa no `I32`. O
`MAXREPEAT`, que é `0xFFFFFFFF`, vira -1, e o motor o compara por
igualdade antes de qualquer outra conta, como o `sre_lib.h` faz, também
no `maxcount` do `count`. Duas palavras são larguras sem sinal que podem
passar de 2^31: a do look-behind e o mínimo do `INFO`. O padrão
`(?<!(?:a{100000}){30000})` tem largura de 3×10^9. O motor lê essas duas
pela função `u32_int` do `re_engine.py`, que compara a palavra com o
`i32_lt_u` e satura em 2^30 - 1. O resultado continua o
do CPython, porque nenhum texto chega a esse tamanho. Os bits de um
`CHARSET` passam pelo `>>` seguido do `&`, que não dependem do sinal. O
`BIGCHARSET` empacota quatro índices de bloco por palavra, em
little-endian, como o CPython do x86 de onde vêm os códigos do fuzz.

O motor cresce o `marks` com o número de grupos e a pilha de contextos
sob demanda. O `Match` lê as marcas com o filtro do `pattern_new_match`
do `sre.c`: um grupo só tem posição se as duas marcas dele estão abaixo
do `lastmark`.

Um teste do passo 22 roda o `re_engine.py` no CPython, com o módulo dos
intrínsecos do passo 21, e compara o resultado com o `_sre` sobre os
mesmos códigos, para 40 mil padrões aleatórios.

- O módulo imita o `i32` do WASM. Ele passa as palavras do `_sre` para o
  valor com sinal, dá a volta no `<<` e para o teste num valor fora dos
  32 bits.
- O teste compara as posições de todos os grupos, o `lastindex` e o
  `lastgroup`. Ele chama o `match`, o `search` e o `fullmatch`, com `pos`
  e `endpos`, e o `finditer` com matches vazios.
- Os padrões cobrem o `GROUPREF_EXISTS`, o `ATOMIC_GROUP`, o
  `POSSESSIVE_REPEAT`, o look-behind, o `BIGCHARSET` com caracteres fora
  do BMP, o `RANGE_UNI_IGNORE` e o `(?i)` com os `_EXTRA_CASES`.
- Os textos têm até 30 caracteres, para que um backtracking exponencial
  não trave o teste.

O passo 23 repete uma parte desse fuzz com o programa compilado, no deno.

- As flags são um `IntFlag`, e `print(re.I)` escreve `re.IGNORECASE`. O
  cache do `re.compile` entra, porque `re.compile('a') is
  re.compile('a')`. O `repr` do `Match` e o do `Pattern` são os do CPython.
- Param com o `Limit` o `findall` com mais de um grupo, o padrão que dá um
  `FutureWarning` e o `\N{...}`.
- O `re/__init__.py` também fica no prelude, como `re.py`, e o `import
  re` chega a ele como o `import math` chega ao `math.py`. A seção "O
  passo 23", abaixo, diz por quê.

O passo 23 traz a camada do `sre.c` e do `re/__init__.py`, cada regra com
um teste:

- o `state_init`, que corta o `pos` e o `endpos` e falha com `pos >
  endpos`;
- o `must_advance` do `finditer`, do `sub` e do `split`, com as regras do
  match vazio do 3.7;
- o `sub` com um texto sem `\`, com uma função e com o `count`, e o
  `subn`;
- o `expand_template`, em que um grupo sem match vira `""`, e o
  `Match.expand`;
- o `group`, o `__getitem__`, o `start`, o `end` e o `span` com -1, o
  `groups(default)`, o `groupdict` e o `IndexError` do grupo que não
  existe;
- o `re.escape`.

O protótipo achou três problemas no compilador, e cada um tem um commit
antes do passo 21:

- Uma classe do prelude que chega a si mesma pelos campos leva o
  compilador a uma recursão sem fim. O `prelude_class_of` calcula o
  `copy_form` antes de registrar a cópia. A correção reserva o `ClassId`
  da cópia antes, e o teste tem um campo do próprio tipo e o ciclo entre
  duas classes do 21, o `Item.sub` e o `SubPattern.data`.
- Uma função do prelude que termina em `stop()` é recusada como "may end
  without a return". O `never` só conhece as funções do `never_returns`,
  que ganha uma função quando a assinatura dela é baixada, e o `stop`
  nunca entra. A correção lê o `Never` do tipo de retorno pelo checker.
- Um local que um laço atualiza a partir do `code` foi recusado como "an
  argument of this type" e "this operator on a union", e passou com uma
  anotação `: int`. O checker dava `int | Unknown` à variável do laço por
  dois caminhos. O subscript de uma lista por um índice `int | Unknown`
  separava a união e dava `Unknown` para o membro dinâmico. Uma chamada
  genérica sobre um nome cujo estreitamento ainda estava pendente no
  ciclo resolvia o `T` como `Unknown`. As duas correções ficam no fork do
  ruff, e o teste do compilador tem um laço de cada caminho.

#### Os inteiros de máquina

O prelude ganha dois inteiros de máquina, o `I32` e o `I64`, com a
aritmética do WASM. A soma, a subtração, a multiplicação e o `<<` dão a
volta na largura, sem a conferência dos 31 bits do `int`. O motor do `re`
usa o `I32`, e o `hash` do CPython usa o `I64`.

Os dois ficam no `intrinsics.pyi`, que só o prelude importa, e não num
`ctypes`. No CPython, o `c_int32` não tem operadores e compara por
identidade, e o ty recusaria `a + b` pelo stub do typeshed.

O `I64` já existe com outro nome. O `Hash` de hoje é um inteiro de 64
bits que só o prelude guarda, com um `Rep::Hash` que vira `i64`, e ele
passa a se chamar `I64`. Os intrínsecos `hash_slot`, `hash_shift` e
`hash_eq` viram operações do `I64`. As contas do `tuplehash` e do
`frozenset_hash`, que hoje o emissor escreve em Rust, vão para o
`tuple.py` e o `set.py`. O `Expr::Hash`, que dá o `hash` de um `int`, de
um `float`, de um `str` e do `None`, fica no emissor.

O contrato:

- O `intrinsics.pyi` declara cada operador como método da classe. Os de
  conta e os de ordem recebem só outro valor da mesma classe. O `__eq__`
  e o `__ne__` recebem um `object`, porque o ty recusa um `__eq__` mais
  estreito que o do `object`. O compilador recusa um `==` ou um `!=` com
  um operando de outro tipo, porque `h == -1` com `h: I64` passaria pelo
  checker e daria sempre `False`.
- Uma operação que o Python não tem é uma função com o nome da instrução
  do WASM, como `i64_shr_u`, `i64_rotl` e `i32_lt_u`. Os dois argumentos
  são do mesmo tipo, também a contagem de um deslocamento.
- Um operador ou uma função entra no `.pyi` junto com o primeiro código do
  prelude que o usa, e esse código é o teste dele.
- Todo deslocamento, o `<<`, o `>>`, o `i64_shr_u` e o `i64_rotl`, pede
  uma contagem de 0 até a largura menos 1, como o `array_get` pede um
  índice dentro do array. O WASM usa só os bits baixos da contagem, e o
  Python daria outro resultado fora dessa faixa. Quando a contagem é um
  `i32(k)` ou um `i64(k)` com um `k` literal, o compilador recusa um `k`
  fora da faixa. Todo deslocamento do `hash` tem uma contagem assim: 5,
  11, 16, 25 e 31. Uma contagem variável, como as do motor do `re`, não
  tem conferência no código compilado. O módulo dos intrínsecos do teste
  do passo 21 para o teste numa contagem fora da faixa.
- O `>>` é o `shr_s`, que dá o mesmo que o `>>` do Python. As comparações
  de ordem são com sinal.
- Não há `//`, `%`, `/` nem `**`. O `div_s` do WASM corta para zero e
  para o programa num divisor zero, o que não é a divisão do Python.
- O `i32(n)` e o `i64(n)` criam um valor a partir de um `int`. O
  `intrinsic` de hoje baixa os argumentos antes de olhar o nome, e um
  literal acima dos 31 bits falha no `int_literal`. Por isso o `i32` e o
  `i64` são tratados antes dessa baixa. Um argumento que é um literal, com
  ou sem um `-` na frente, é lido do AST e vira a constante. O literal vai
  de -2^(w-1) a 2^w - 1, e um literal acima de 2^(w-1) - 1 dá a volta
  para o negativo. Assim o `MAXREPEAT` se escreve `i32(0xFFFFFFFF)`, e o
  `XXPRIME_1` do `tuplehash` se escreve como no CPython. O compilador
  recusa um literal fora da faixa. Uma constante que o CPython calcula,
  como `XXPRIME_5 ^ 3527539`, vai escrita já calculada. Fora do literal,
  o argumento é um `int` de 31 bits, que sempre cabe.
- O `i32_int` e o `i64_int` voltam para o `int` e param com o `Limit` fora
  dos 31 bits. O `i64_int` é o `HashAsInt` de hoje.
- O compilador recusa os dois misturados entre si ou com o `int`, numa
  união, em qualquer coleção além do `Array`, no `print`, no `str`, no
  `repr`, no `hash` e como verdade. A recusa só alcança quem escreve o
  prelude, porque nenhum programa vê esses tipos. Cada recusa vale para
  os dois tipos desde o primeiro commit que a escreve, e o `I32` as
  herda. A recusa como verdade ainda não existe. Hoje o `truth` aceita um
  `Rep::Hash`, e o emissor chega ao `unreachable!` do `truth`.

Os operadores entram no começo do `binary`, que também cobre o `+=` pelo
`augmented_pair`, e no começo do `compare_lowered`. Um valor `Rep::Hash`
não tem classe nem protocolo, e hoje passa direto pelo
`has_protocol_operand`, pelo `special_arith` e pelo `special_compare`
até o `int_value`, que o recusa.

Na representação, o `Rep::Hash` vira `Rep::I64`, e entra um `Rep::I32`. O
`Array[I32]` tem um `ArrayId` diferente do `Array[int]`, porque o
`array_of` usa o rep como chave. Uma operação vira um nó só da IR, com a
operação e a largura, e o emissor tira a instrução de uma tabela. A
tabela cobre as duas larguras, e o `.pyi` decide o que chega nela.

Ficam de fora os outros tipos do WASM. O `f64` já é o `float`, e o
`i31ref` já é o `int`. O `f32` arredonda cada conta para 24 bits, o que
nenhum valor do Python faz, e o `v128` não tem uso no prelude. Também
ficam de fora a divisão, o `clz`, o `ctz`, o `popcnt`, o `rotr` e a
conversão entre as duas larguras. Cada um entra no `.pyi` com o primeiro
código que o usa.

O módulo dos intrínsecos que o teste do 21 traz para o CPython imita só o
`I32`, porque o código do `I64` não roda no CPython. O `i32` dele aceita
só de -2^31 a 2^32 - 1, que é o que um literal ou um `int` de 31 bits
dão no código compilado.

As medidas dos commits 3 e 4 são testes com nome no `measure.rs`, com o
`shortest_deno_run`, para que o antes possa rodar de novo. A base do
tamanho é a de hoje: nível 0 = 31090/31636/14792 bytes e corpus = 1639621
bytes. Um commit que piora o tempo em mais de 5%, ou cresce em mais de
1% o corpus ou qualquer um dos três programas do nível 0, volta para o
usuário antes de entrar.

Os commits:

1. `compiler: rename the Hash of the prelude to I64`. Renomeia a classe,
   o `Rep::Hash`, o `HashAsInt` e os usos no `dict.py`, no `set.py`, no
   `tuple.py` e no `range.py`, sem mudar o que o programa faz.
2. `compiler: refuse the truth of a machine integer`. O `truth_of_shape`
   recusa um valor `I64` ou `I32` como verdade, onde hoje o emissor chega
   ao `unreachable!`. Nenhum programa alcança a recusa, e o teste é de
   unidade no lowering, sobre um corpo do prelude.
3. `compiler: probe a hash table with operators of I64`. Entram o nó da
   IR, o `&`, o `==` e o `!=` do `I64`, o `i64`, o `i64_int` e o
   `i64_shr_u`, e a recusa do `==` e do `!=` com um operando de outro
   tipo. Saem o `hash_slot`, o
   `hash_shift` e o `hash_eq`, com os nós deles na IR. O teste novo tem um
   `dict` e um `set` com chaves de `hash` negativo que colidem na máscara,
   como múltiplos negativos de 1024, com busca, remoção e busca de novo, e
   a igualdade de dois `frozenset`s que já deram o `hash`, comparados com o
   CPython. O `i64_int` confere os 31 bits a cada passo da sondagem, e a
   medida é um `dict` com 10^6 chaves `int`. Se o tempo piorar, entra no
   lugar o intrínseco `i64_low(h, mask) -> int`, sem conferência, que pede
   uma máscara não negativa, como o `array_get` pede um índice dentro do
   array.
4. `compiler: hash a tuple and a frozenset in the prelude`. Entram o `+`,
   o `*`, o `^` e o `<<` do `I64`, o `i64_rotl` e as funções do
   `tuplehash` e do `frozenset_hash` em Python. O `tuple.py` expõe três
   funções de módulo, para o começo, para um item e para o fim, e o
   `Tuple.hash` e o `range.py` passam a usá-las. O `hash` dos campos de
   uma classe, que hoje é o `Expr::HashTuple`, encadeia as mesmas três
   pelo `prelude_call_at`. Saem os nós `HashTuple*` e `HashSet*` da IR e o
   código deles no emissor. Os testes comparam com o CPython o `hash` de
   tuplas vazias, aninhadas e com itens de `hash` negativo, de `range`, de
   `frozenset` vazio e com vários itens e de dataclass com `frozen=True`.
   A medida é um `dict` com 10^6 chaves de tupla, um com 10^5 chaves de
   dataclass com `frozen=True` e um `set` com 10^5 `frozenset`s.

O `I32` não tem commit próprio, porque nenhum código do prelude o usa
antes do `re`. A declaração dele no `.pyi` segue a regra do primeiro uso.
O commit do passo 21 declara a classe e o que o porte do compilador de
padrões usa, como o `i32`, o `&`, o `|`, o `<<` e o `==`, e o teste dele
no CPython passa por tudo isso. O commit do passo 22 declara o que só o
motor usa, como o `>>`, as comparações de ordem, o `-`, o `*`, o
`i32_int` e o `i32_lt_u`. O `Rep::I32`, o `Array[I32]` e as linhas do
`I32` na tabela entram no commit do passo 23, junto com o `import re`.
Essas são duas mudanças num commit, de propósito: nenhum código compilado
usa o `I32` antes do `import re`, e o fuzz compilado do 23 é o primeiro
teste que passa por cada operação do motor. O `Rep::I32` também ganha os
braços do `local_type`, do `global` e do `unset` do emissor, e herda as
recusas do contrato.

#### A compilação do padrão, em detalhe

O passo 21 traz para o prelude o `_constants.py`, o `_parser.py`, o
`_compiler.py` e o `_casefix.py` do CPython 3.13.5, como `re_constants.py`,
`re_parser.py`, `re_compiler.py` e `re_casefix.py`, listados no `FILES` do
crate `prelude`. As funções ficam na ordem do original, para que um `diff`
mostre o que mudou. Entra também o `parse_template`, porque o `textfmts.py`
chama o `re.sub` com `r'\1/\2'`. Ele recebe o `groups` e o `groupindex`
como parâmetros, porque o `Pattern` só vem no 23. Ficam de fora o `dump`, o
`dis`, o `_hex_code`, o `__repr__` do `SubPattern` e o padrão de `bytes`,
que o compilador não tem. A flag `re.DEBUG` para com o `Limit`.

O prelude só é compilado quando um programa o usa, então no compilador o
passo 21 passa pelo checker e por nada mais. O teste dele roda no CPython,
e o módulo dos intrínsecos que ele traz serve também ao fuzz do 22. O
motor do 22 lê os códigos do CPython no seu fuzz. Os quatro commits dos
inteiros de máquina, da seção acima, entram antes do 21. O `import re`
do passo 23 é o primeiro a compilar o código do 21 no WASM, e as recusas
dele aparecem ali.

Antes do 21 entra um commit, `compiler: give a module of the prelude its
globals`. Hoje um módulo do prelude não tem globais, e o porte lê dezenas
delas: os códigos, as flags, os conjuntos de caracteres, as tabelas do
`ESCAPES`, do `CATEGORIES` e do `_EXTRA_CASES`, e o cache do `re.compile`
no 23. O `$load` dos módulos do programa não serve como está,
porque o prelude não está nas `units` e é baixado função por função. O
corpo de um módulo do prelude ganha uma função própria, só com as
atribuições, porque as `def` e as `class` continuam cópias preguiçosas.
No fim da baixa, o `main` chama a função de cada módulo do prelude que
teve uma global lida, na ordem dos imports entre eles. O corpo desses
módulos não tem efeito que o programa veja, então rodar antes é igual a
rodar no `import`. Um módulo do prelude passa a ler a global de outro por
um import com nomes, e o `from ._constants import *` do porte vira a
lista dos nomes.

A árvore:

- Os códigos de operação, as flags e as categorias são `int`, com os
  números do CPython. O `_NamedIntConstant` sai, porque o nome só serve
  ao `dump`.
- O par `(op, av)` vira um `Item`, com o `op` e os campos que cada forma
  usa. `a` é o literal, o `AT`, a categoria, o grupo, a direção do
  `ASSERT` ou o mínimo. `b` é o fim do `RANGE`, o máximo ou o `add_flags`
  do `SUBPATTERN`, e `c` é o `del_flags`. `sub` é o `SubPattern` da
  repetição, do grupo, do `ASSERT` e do `ATOMIC_GROUP`, `subs` são os
  ramos do `BRANCH` e do `GROUPREF_EXISTS`, e `items` é o conteúdo do
  `IN`. O grupo `None` do `SUBPATTERN` é o -1, e o `GROUPREF_EXISTS` sem
  o ramo do não tem um só item em `subs`, que o `getwidth` e o `_compile`
  tratam como o ramo vazio.
- O `Item` compara e dá o `hash` como a tupla do CPython: o `op`, os
  campos de número e o `items` por valor, e o `sub` e o `subs` por
  identidade. O prefixo comum do `_parse_sub` e o `_uniq` dependem disso.
- O `CHARSET` guarda os 256 bits como `list[bool]`, e o `BIGCHARSET`
  guarda o mapa de 256 blocos e os blocos. O `bytearray`, o `bytes`, o
  `translate`, o `find` e o `memoryview` do `_optimize_charset` viram
  laços sobre listas, com o mesmo `IndexError` que faz o mapa crescer de
  256 para 65536, o `av` do `fixup` que fica para a segunda volta e o fim
  da sequência no tamanho do mapa. A chave do `comps` é a tupla do bloco.
- O `SubPattern` passa o `data` de forma explícita onde o original usa a
  fatia, a atribuição de fatia, o `del`, o índice negativo e a iteração
  pelo `__getitem__`.

Os números:

- O `Code` é uma classe do prelude com um `Array[I32]` que cresce e os
  métodos que o `_compile` usa: acrescentar, trocar uma palavra e o
  tamanho. Um número do padrão vira `I32` pelo intrínseco `i32`, e o
  `_mk_bitmap` monta as palavras com as operações do `I32`.
- Na lógica, o `MAXREPEAT` é 2^30 - 1, e a função que emite uma contagem
  escreve `i32(0xFFFFFFFF)` para ele. Uma contagem de `{m,n}` a partir de
  2^32 - 1 lança o `OverflowError` do CPython, e uma entre 2^30 - 1 e
  2^32 - 2 para com o `Limit`. O `MAXGROUPS` do CPython é 2^30 - 1 e
  cabe no `int`.
- As larguras do `getwidth` são `float`, com o teto de 2^64 do
  `MAXWIDTH`, e o `MAXREPEAT` conta como 2^32 - 1 nelas. Toda comparação
  delas é com o `MAXCODE` ou com outra largura que já passou por ele, e a
  soma de `float` é monótona, então o resultado é o do CPython. O
  `_compile_info` e o look-behind emitem uma largura de até 2^32 - 1
  pelas duas metades de 16 bits.
- O texto de um número do padrão, de uma contagem, de um grupo ou de um
  `\U`, passa por uma função que compara os dígitos antes de converter, e
  a mensagem de erro escreve o número sem os zeros à esquerda, como o
  `%d` do CPython.

O resto:

- O `_sre.unicode_tolower` é o primeiro código do `str.lower`, e o
  `unicode_iscased` compara o código com o primeiro do `lower` e do
  `upper`, como o `_PyUnicode_ToLowercase` faz. Os intrínsecos
  `lower_at` e `upper_at` já dão isso. Os do ASCII ficam em Python.
- O `iscased`, o `tolower` e o `fixup` seguem como valores de função.
- O `re.PatternError` vai para o `re_constants.py`, como no CPython, com
  `msg`, `pattern`, `pos`, `lineno` e `colno`, o `args` só com a mensagem
  e o texto do CPython, com a linha e a coluna quando o padrão tem mais
  de uma linha.
  O `re.` do nome no traceback entra no 23. O `raise ... from None`, o
  `IndexError` do `\g<nome>` desconhecido, o `OverflowError` e os dois
  `ValueError` do `fix_flags` são os do CPython.
- No CPython, um `PatternError` que ninguém pega escreve os quadros do
  `re/__init__.py`, do `_compiler.py` e do `_parser.py`, que dependem do
  aninhamento do padrão. Aqui ele para com o `Limit`. Um `PatternError`
  que o programa pega segue igual.
- O prelude não conta a profundidade das chamadas, e o CPython lança o
  `RecursionError` perto de 490 grupos aninhados. O parser para com o
  `Limit` a partir de 100 níveis de aninhamento.
- O `\N{...}` com um nome para com o `Limit`, porque pede o
  `unicodedata`. O `\N` sem `{` e o `\N{}` lançam o erro do CPython. Os
  três `FutureWarning` também param com o `Limit`. Os dois
  `DeprecationWarning` estão num ramo que nunca roda.
- O `isidentifier`, o `isalpha`, o `isdecimal`, o `isascii`, o `repr`, o
  `count` e o `rfind` do `str` já seguem o Unicode 15.1.
- O cache do 23 segue os dois caches do `_compile` do CPython, como a
  seção "O passo 23" descreve.

O que a implementação do 21 decidiu:

- O `PatternError` ficou no `re_constants.py`, e não no `exceptions.py`.
  Lá o `Exception` é a classe do prelude, e o ty só aceita o `raise` de
  uma classe que desce do `BaseException` do typeshed.
- O `Tokenizer` dá `""` no fim do padrão, onde o CPython dá `None`, para
  que o `get` dê sempre um `str`. Nenhum token do padrão é vazio.
- O `compile` devolve um `Compiled`, com o que o `_sre.compile` recebe:
  as flags, o `Code`, o número de grupos, o `groupindex` e o
  `indexgroup`. O `Code` tem o `emit`, que acrescenta um `int` como
  palavra, e o `__setitem__` também recebe um `int`.
- O `I32` declara só o `|` e o `<<`, que o `_mk_bitmap` e o
  `_bytes_to_codes` usam, pela regra do primeiro uso.
- O teste roda o `compile_codes.py`, em `compiler/tests/re/`, que monta
  um pacote do prelude com o `intrinsics.py` de lá e compara com o
  CPython os padrões fixos, 4000 padrões do `patterns.py` com todas as
  flags, os modelos do `parse_template` e o `unicode_iscased`, o
  `unicode_tolower` e os do ASCII em todos os code points. Com 100 mil
  padrões, nenhum diverge.

O que a implementação do 22 decidiu:

- O `re_engine.py` expõe o `State`, que faz o papel do `state_init` e
  corta o `pos` e o `endpos`, o `reset`, o `match`, o `search` e o
  `spans`, que lê as marcas com o filtro do `pattern_new_match`. O
  `match_all` do `fullmatch` e o `must_advance` do `finditer` são campos
  que o chamador liga, como o `sre.c` faz. O `Match` e o `Pattern` vêm
  no 23, sobre essas funções.
- As posições e as contagens são `int`. Uma palavra vira `int` pelo
  `i32_int`, e só os bits do `CHARSET` e do `BIGCHARSET` ficam no `I32`,
  com o `>>` e o `&`. Por isso o `I32` declara só o `&`, o `>>`, o
  `i32_int` e o `i32_lt_u`, e não as comparações de ordem, o `-` e o `*`
  que o plano supunha.
- Os pontos de volta do `SRE(match)` viram valores de um `step`, num laço
  só. Um contexto são 8 `int`s num `Array`, e os `SRE_REPEAT` ficam num
  pool que cresce e encolhe como uma pilha, porque o `sre_lib.h` libera
  cada um na ordem inversa da criação. O `count` chama o `_match` de novo
  para um item de um caractere, como o original, com a pilha acima da do
  chamador.
- As operações do locale param com o `Limit`, porque só um padrão de
  `bytes` aceita o `re.LOCALE`.
- O `AT_END_LINE` com o `ptr` depois do `end`, num `match` com `pos >
  endpos`, lê o NUL do fim do texto no CPython. O motor dá o mesmo sem ler
  fora do texto.
- O teste roda o `match_codes.py` sobre os códigos do CPython, com 4000
  padrões do `patterns.py` por padrão. Com 40 mil, nenhum diverge. O
  motor roda antes do CPython, e o teste pula o resto de um padrão quando
  uma chamada lê mais de 20 mil itens de um array, do código, das marcas
  ou das pilhas, como numa repetição de 65536 grupos vazios ou num
  backtracking exponencial. O `_sre` faz os
  mesmos passos, então o limite vale para os dois, e o resultado não
  depende da carga da máquina. Os padrões fixos nunca são pulados, e o
  teste falha se pular mais de 5% dos outros. Cada mutação conferida do
  motor, como o `lastindex`, a volta das marcas do `BRANCH`, do
  `ASSERT_NOT` e do `POSSESSIVE_REPEAT`, a ordem dos bytes do
  `BIGCHARSET`, o `RANGE_UNI_IGNORE` e a tabela de overlap, faz o teste
  falhar ou travar.
- O `prelude::load` carrega todo módulo do prelude, e com isso o checker
  lê os módulos `re_*` em toda compilação, mesmo num programa sem `import
  re`. O passo 23 carrega esses módulos só quando o programa importa o
  `re`.
- O laço do `_match` escolhe o braço por duas cadeias de `if` e `elif`,
  uma sobre o `op`, com cerca de 30 braços, e outra sobre o `step`, com
  cerca de 28. O compilador só emite `br_table` no `Stmt::Switch` e nos
  geradores. O passo 23 mede no V8, com e sem o `wasm-opt`, se uma cadeia
  de `==` sobre constantes pequenas pede um `br_table`, e se as constantes
  do `re_constants` viram constantes ou leituras de global.

#### O passo 23

O plano pedia que o passo 23 conferisse antes o caminho do `re/__init__.py`
como um módulo comum do programa. Uma sonda de 10/dez mostrou que esse
caminho não existe. Um módulo do programa não importa do prelude, e com o
`from __spython_prelude__... import` liberado, o compilador recusou a
primeira chamada de uma função do prelude, porque baixou o nome como um
valor de função qualquer. O usuário escolheu em 10/dez pôr tudo no
prelude.

O desenho:

- O `re.py` do prelude é o `re/__init__.py` do CPython 3.13.5 tipado, com
  o `RegexFlag`, as funções do módulo e o `_compile` com os dois caches, e
  a camada do `sre.c`, com o `Pattern` e o `Match` sobre o `State` do
  `re_engine.py`. As funções ficam na ordem do original.
- O `re.pyi` do engine só reexporta o `re.py` do prelude, nome por nome,
  como `from __spython_prelude__.re import compile as compile`. Assim o
  checker dá ao programa os tipos do prelude, e o compilador segue as
  regras que já tem para uma classe e uma função do prelude. O tipo de um
  `Match` e de um `Pattern` é uma cópia de uma classe do prelude, pelo
  braço do `rep_of` que já existe.
- O `Match` e o `Pattern` são genéricos num parâmetro, que tem o `str`
  como padrão, pela PEP 696. Assim `re.Match` sozinho, que o
  pygments escreve 88 vezes, é `Match[str]`, e `re.Match[str]` também vale.
  Com o `AnyStr` do typeshed, `re.Match` sozinho daria `Match[Unknown]`,
  que o compilador não baixa. O `typing.pyi` do typeshed importa os dois
  do `re`, e passa a ver os do prelude. Se o ty ou o compilador recusarem o
  default, os dois deixam de ser genéricos, e o `re.Match[str]` é
  recusado pelo checker.
- O `import re` chega ao `re.py` do prelude como o `import math` chega ao
  `math.py`. O `re` entra no `MODULES` do `stmt.rs`, e uma chamada
  `re.f(...)` ou `f(...)`, depois de `from re import f`, passa pelo
  `bound_call` sobre a unidade do `re`, o caminho das funções do
  `builtins.py` do prelude. A leitura de `re.I` é a leitura de uma global
  do `re.py`.
- Nenhum dos dois caminhos existe para o programa ainda. O `math` não
  chega ao `math.py` como módulo. O `imported_member` do `expr.rs` manda
  `math.f(...)` ao `math_call`, um `match` por nome no `math.rs`, e o
  `math.pi` é uma constante do `math_constant`. O commit 4 põe no
  `expr.rs` um braço do `re` ao lado do braço do `math`, que chama o
  `bound_call` sobre a unidade do `re`. O `prelude_global` só serve ao
  código do prelude, porque o `vars.rs` o chama com o `in_prelude`, e lê a
  unidade em que a baixa está. O commit 5 põe no `lower_expr` um braço do
  `re` que lê a global do `re.py` pelo `load_prelude_globals` dessa
  unidade.

##### O checker e o backend

O `check_file_keeping_db` ganha o backend, um `enum Backend` do engine com
`RustPython` e `WasmGc`. O CLI passa o backend que recebeu, e a página e o
REPL passam o `RustPython`. Com o `WasmGc`, o `AVAILABLE_MODULES` tem
também o `re`, e a mensagem do `unavailable-module` o lista.

O stub fica no `extra-paths`, que o ty olha antes do diretório do programa
e do typeshed. Com ele, o `check_module` do `checker.rs` acha o `re` num
caminho que não é da biblioteca padrão nem do programa, e aceita o import
pelo braço `!path.is_first_party()`, sem olhar o `AVAILABLE_MODULES`. O
backend no `AVAILABLE_MODULES` só muda a mensagem, e para isso o
`annotation_check` e o `Checker` recebem o backend também. O `spython
check` não tem `--backend` e passa o `RustPython`, então ele recusa o
`import re` que o `spython run --backend wasmgc` aceita.

O stub chega ao ty por três lugares, e os três recebem o backend. O
`OverlaySystem::new` do `check/native/overlay.rs` serve a biblioteca ao
`check_file_keeping_db`, pelo `spython_lib::packages`, e não pelo
`write_into`. O `write_into` serve ao `in_memory_project_at` do
`check.rs`, que o `check_source`, o REPL e o `synthetic_project` dos
doctests usam. O `check_file_doctests` monta um projeto novo para os
exemplos, e o `spython test --backend wasmgc` compila os exemplos nesse
projeto, pelo `into_doctests`. Sem o backend ali, um arquivo com `import
re` e um exemplo falha no check dos exemplos. O `packages` dá pacotes, e
o `re.pyi` é um arquivo solto na raiz da biblioteca, então os dois
lugares que escrevem a biblioteca ganham esse arquivo à parte.

O `re.pyi` entra no diretório da biblioteca embutida, ao lado do
`spython/`, só com o `WasmGc`. Com o `RustPython`, o stub não existe, e o
`import re` continua recusado como hoje. O stub também não entra quando o
diretório do programa tem um `re.py` ou um `re/`. Nada do CPython importa
o `re` antes do programa, como `sys.modules` mostra no 3.13.5, e então o
CPython roda esse arquivo. Sem o stub, o checker resolve o `import re`
para o arquivo, e o compilador o recusa, porque o `re` está no
`LOADED_MODULES`.

Essa recusa vale hoje, e uma sonda de 10/dez a confirmou com um `re.py`
ao lado do programa. Ela deixa de valer quando o `re` entra no `MODULES`.
O `imported_modules` do `modules.rs` para no `is_library` antes do
`module_source`, que é onde o `LOADED_MODULES` recusa, e o
`import_modules` aceita o import pelo `is_library` sem módulo do
programa. O commit 4 trata o `re` como biblioteca só quando o import
resolve para o stub, e o teste dele tem um `re.py` ao lado do programa.

Os testes do compilador usam o `check_source` e o `check_file_keeping_db`.
O `check_source` ganha uma variante com o backend, e um teste do `re` a
usa com o `WasmGc`. O `corpus.rs`, o `main.rs` e o `measure.rs` dos testes
do compilador chamam o `check_file_keeping_db`, e passam o `WasmGc`.

##### A carga do prelude

O `prelude::load` deixa de carregar o `re.py` e os `re_*.py` num programa
que não importa o `re`. Hoje ele carrega todo módulo do prelude, e o
checker monta o modelo dos módulos `re_*` em toda compilação. O `load`
recebe se algum módulo do programa importa o `re`, que o `sources` já
percorre.

Hoje o `lower_program` chama o `prelude::load` antes do `modules::sources`,
e o commit inverte a ordem. O `imported_modules` não dá um módulo da
biblioteca, então a pergunta lê o `imports_in` de cada fonte, e não a
lista que o `sources` devolve.

##### O `RegexFlag`

O `re.py` declara `class RegexFlag(IntFlag)` com o `@global_enum`, os
membros do CPython 3.13.5 e as globais `A`, `I`, `L`, `U`, `M`, `S`, `X`,
`NOFLAG`, `ASCII`, `IGNORECASE` e as outras, com o mesmo objeto, de modo
que `re.I is re.IGNORECASE`.

Hoje o compilador declara um `Enum` só a partir de um módulo do programa,
e o `enum.py` do prelude é o `EnumType` dos enums do programa. O commit do
`RegexFlag` declara do mesmo jeito os enums de um módulo carregado do
prelude, e lê o `@global_enum` só no prelude. Com ele, o `repr` e o `str`
de um membro são os do `global_flag_repr` do CPython: `re.IGNORECASE`,
`re.IGNORECASE|re.MULTILINE`, `re.IGNORECASE|0x400` para um bit sem
membro junto de um membro, `re.RegexFlag(1024)` quando nenhum bit tem
membro, e `re.NOFLAG` para o zero. Os nomes vêm na ordem do corpo da
classe, e não na do valor, então `re.I|re.A` escreve
`re.ASCII|re.IGNORECASE`. O `~re.I` vale 509 e escreve
`re.ASCII|re.LOCALE|re.UNICODE|re.MULTILINE|re.DOTALL|re.VERBOSE|re.DEBUG|0x1`,
porque o `KEEP` inverte sobre os 9 bits da máscara, e o bit 1, que era o
`TEMPLATE`, não tem mais membro. O `format` e o f-string sem especificação
dão o mesmo que o `str`. Com uma especificação, eles formatam o `int`, e
`f"{re.I:>3}"` dá `"  2"`. `type(re.I)` escreve `<flag 'RegexFlag'>`. O
`~`, o `|`, o `&` e o `^` seguem o `IntFlag` do programa, com o
`Boundary::Keep`. O 3.13 não tem mais o `TEMPLATE` nem o `T`, e o
`re.error` é o mesmo objeto que o `re.PatternError`.

Um membro passa para um parâmetro `int`, como o `flags: int = re.MULTILINE`
do pygments, e continua o objeto do membro, como já acontece com um
`IntFlag` do programa. O `_compile` do prelude lê o valor como o CPython,
com `if isinstance(flags, RegexFlag): flags = flags.value`. O commit
confere que uma conta do prelude com um `int` que é um membro dá o
resultado do valor, como no código do programa.

No prelude, um `int` é um `Rep::Int`, e não o valor uniforme do programa.
O `bound_call` passa o membro a um parâmetro `int` do prelude pelo
`prelude_arg` e pelo `int_arg`, que o trocam pelo valor com o `index_of`,
como uma sonda de 10/dez mostrou com o `bin` e o `str.split` de um membro
de um `IntFlag` do programa. Assim o `_compile` compilado recebe o valor,
e o `isinstance(flags, RegexFlag)` sobre um `Rep::Int` só serve ao teste
no CPython. O commit confere que o compilador baixa esse `isinstance`, ou
tira a linha do `re.py`.

O braço do `rep_of` que dá a cópia de uma classe do prelude vem antes dos
braços de um `Enum`, e pega um `Shape::Instance` do `RegexFlag`, cujo
arquivo é o `re.py`. Ali o `prelude_class_of` pede a forma de classe
comum. O commit do `RegexFlag` põe o teste de enum antes desse braço.

##### O cache

O `is` mostra os dois caches do `_compile`. O `_cache2` guarda 256
padrões, é olhado primeiro e tira o mais antigo. O `_cache` guarda 512 e
tira o usado há mais tempo, mas um padrão só vai para o fim do `_cache`
quando não está no `_cache2`. Assim, depois de `p0 = re.compile('p0')` e
de 599 padrões novos, `re.compile('p0') is p0` dá `False` se o programa
compilou o `'p0'` de novo depois do 99º padrão novo, e `True` se o
compilou de novo depois do 299º. A chave é o tipo, o
texto e o `int` das flags, então `re.compile('a', re.I) is
re.compile('a', 2)`. Um `Pattern` passado ao `_compile` volta ele mesmo e
não entra no cache. O `re.purge` esvazia os dois. O `re.py` copia o
`_compile` como está, e um teste confere esses casos.

##### O `Pattern` e o `Match`

Entram os métodos e os atributos do 3.13.5 que o typeshed declara, menos o
`scanner`, que não é documentado, e o padrão de `bytes`. O `Match.group`
tem duas sobrecargas, sem argumento, que dá `str`, e com um grupo, que dá
`str | None`. O `group` com dois grupos ou mais fica de fora, e o checker o
recusa. A implementação dá `str | None`, e o compilador estreita o
resultado para o tipo que o checker dá à chamada. O commit confere que o
prelude aceita uma sobrecarga num método. Se não aceitar, as duas viram
dois métodos do prelude, e o compilador escolhe pelo número de
argumentos.

Os atributos só de leitura, como o `string`, o `pos` e o `lastindex` do
`Match`, e o `pattern`, o `flags` e o `groups` do `Pattern`, são
`@property` sobre campos privados, para que o checker recuse a
atribuição, como o CPython lança `AttributeError`. O commit confere que o
compilador aceita um `@property` numa classe do prelude.

O `repr` do `Match` é `<re.Match object; span=(0, 1), match='a'>`, e o do
`Pattern` é `re.compile('a(b)', re.IGNORECASE|re.MULTILINE)`. O `sre.c`
corta o `repr` do texto do padrão em 200 caracteres e o do grupo 0 do
`Match` em 50, e o corte tira a aspa do fim. As flags do `repr` são as do
padrão compilado, então `re.compile('(?i)a')` também escreve
`re.IGNORECASE`. Elas vêm na ordem IGNORECASE, LOCALE, MULTILINE, DOTALL,
UNICODE, VERBOSE, DEBUG e ASCII, com o resto em hexadecimal, como
`re.IGNORECASE|re.ASCII|0x1000`. O `re.UNICODE` some quando é a única das
três flags de locale, o que vale para todo padrão de `str` sem `re.A`. O
`flags` do `Pattern` é um `int` que inclui esse `re.UNICODE`, e
`re.compile('a', re.I).flags` escreve 34.

O `type` dos dois escreve `<class 're.Pattern'>` e `<class 're.Match'>`, e
as mensagens do CPython usam esses nomes, como em `unsupported operand
type(s) for +: 're.Pattern' and 'int'`. O `<` entre dois `Pattern`s lança
o `TypeError`, e o `Match` compara e dá o `hash` pela identidade. O
`__copy__` e o `__deepcopy__` devolvem o próprio objeto.

Hoje esses nomes não saem assim. O `type_name_of` do `class.rs` dá a uma
cópia do prelude sem o método `type_name` o nome da classe em minúsculas,
como `match`. O `Builtins.of` do `type.py` dá o módulo `builtins` a todo
nome menos o `EnumType` e o `_TypedDictMeta`, e o `type` escreveria
`<class 'Match'>`. O commit 4 dá o `type_name` às classes do `re.py` e o
módulo `re` a esses nomes no `Builtins.of`.

Um método do `Pattern` ou do `Match` passa pelo `copy_method_call` do
`prelude.rs`, e não pelo `bound_call`. Ele recusa um argumento por nome,
com "a call of a method with keyword arguments", e o `prelude_args` dá
`None` a um parâmetro sem argumento. Então `p.match(s)`, com `pos: int =
0` no `re.py`, seria recusado por "an argument of this type". O commit 4
faz o `copy_method_call` ligar os argumentos pelo `call_bindings` e tomar
o default literal, como o `bound_call` faz, ou o `re.py` segue a regra de
hoje, com o `_or` e o `_or_none` para cada default. O pygments não chama
um método do `re` com argumento por nome, mas o `re.search(exp, text,
flags=...)` do `make.py` chega ao `bound_call`, que aceita. O `bound_call`
só aceita um default literal, então o `endpos` do `re.py` tem um literal
no lugar do `sys.maxsize`.

O `Pattern` compara pelo padrão, pelas flags e pelo código, como o
`pattern_richcompare`. O `hash` de um `Pattern` para com o `Limit`, e
com ele um `Pattern` num `set` ou como chave de um `dict`. O CPython dá o
`pattern_hash`, que o teste conferiu com o `PYTHONHASHSEED=0`. Ele é o
`hash` do texto, xor o `_Py_HashBytes` das palavras do código em
little-endian, xor as flags, xor o tamanho do código, com -1 trocado por
-2. Igualar pede um intrínseco que passe o `Array[I32]` pelo SipHash do
`hash` do `str`, e fica para quando um programa precisar. O cache do `re`
não usa esse `hash`, porque a chave dele é o tipo, o texto e as flags.

O `groupindex` fica de fora do stub. O CPython dá um `mappingproxy`, que
escreve `mappingproxy({'x': 1})` e recusa a escrita, e o prelude não tem
essa classe. O pygments não o usa. O iterador do `finditer` é um
`callable_iterator` no CPython, com o `repr` `<callable_iterator object
at 0x...>`. O iterador do `re.py` é uma subclasse de `Iter[Match[T]]`
cujo `type_name` dá `"callable_iterator"`, como o `list_iterator` do
`list.py`.

O `sub` e o `subn` recebem um `str | Callable[[Match[str]], str]`. O
commit confere que o prelude aceita essa união num parâmetro. Se não
aceitar, o `re.py` tem uma função para cada forma, e o compilador escolhe
pelo tipo que o checker dá ao argumento.

No 3.13, o `re.sub`, o `re.subn` e o `re.split` aceitam o `count`, o
`maxsplit` e as `flags` por posição, mas escrevem no stderr um
`DeprecationWarning` com a linha do chamador quando ele é o `__main__`,
como `t.py:2: DeprecationWarning: 'count' is passed as positional
argument`. O `re.py` declara esses parâmetros só por nome, e o checker
recusa a forma por posição. O pygments não a usa. Os métodos do `Pattern`
aceitam o `count` e o `maxsplit` por posição sem aviso. Um `count` ou um
`maxsplit` negativo não troca nem corta nada, e `re.split('a', 'bab',
maxsplit=-1)` dá `['bab']`. O `findall` de um padrão com um grupo dá `''`
para o grupo sem match, e o `split` dá `None`.

##### Os quadros do `re/__init__.py`

As funções do `re/__init__.py` são Python no CPython, e um traceback que
passa por elas tem um quadro de cada uma, com o caminho
`/usr/lib/python3.13/re/__init__.py`. Os métodos do `Pattern` e do
`Match` são C e não têm quadro próprio, como as funções do prelude. Duas
exceções passam só pelos quadros do `re/__init__.py`: a da função que o
programa dá ao `re.sub` ou ao `re.subn`, e o `ValueError` do `_compile`
com um `Pattern` e flags. O quadro do `_compile` mostra o `raise` em duas
linhas, sem `^`, e o do `compile` também não tem linha de `^`, porque a
chamada cobre a linha toda. Um `cpython/re.rs` tem a linha, o código e as
marcas `~` e `^` de cada quadro, como o `cpython/enums.rs` tem os do
`enum.py`, e o `library_frame` passa a servir aos dois módulos.

Outras exceções passam também pelos quadros do `_compiler.py` e do
`_parser.py`, e param com o `Limit` quando chegam ao topo, como diz a
seção abaixo. O `_compile` chama o `_compiler.compile`, e por ele saem o
`PatternError`, o `OverflowError` da contagem grande e os dois
`ValueError` do `fix_flags`. Um modelo com `\` no `re.sub`, no `re.subn`,
no `Pattern.sub`, no `Pattern.subn` e no `Match.expand` passa pelo
`_compile_template` do `re/__init__.py` e pelo `parse_template` do
`_parser.py`, também a partir de um método do `Pattern` ou do `Match`. Por
ali saem o `PatternError`, como `invalid group reference 3`, e o
`IndexError` do `\g<nome>` desconhecido. O resto não chega a esses
quadros num programa que o checker aceita. O stub recusa o padrão que não
é `str`, o `re.escape` de outra coisa e a função que não dá `str`, e o
`count`, o `maxsplit` e as `flags` por posição.

##### Os limites

Param com o `Limit`:

- uma exceção que sai do `re_parser.py` ou do `re_compiler.py` e que
  ninguém pega, porque os quadros do `_parser.py` dependem do
  aninhamento do padrão. Não basta olhar a classe. O `IndexError` do
  `\g<nome>`, o `OverflowError` e o `ValueError` do `fix_flags` também
  saem dali, e um `IndexError` ou um `ValueError` do programa não param.
  O escritor do traceback para com o `Limit` quando a exceção passou por
  uma função desses dois módulos, e uma exceção que o programa pega segue
  igual. Uma função do prelude não põe quadro na exceção, então essa
  marca é nova, e o teste de classe que o `system_exit` do
  `emit/runtime/exc.rs` faz no começo do `uncaught` não basta. O
  `uncaught` escreve o traceback de cada exceção da cadeia, e uma exceção
  marcada que é o `__context__` ou o `__cause__` da que chega ao topo
  também para com o `Limit`, como num `except re.error: raise
  ValueError()`;
- o `findall` de um padrão com mais de um grupo, porque o tipo do
  resultado é `list[str]`;
- o `re.DEBUG`, o `\N{...}` com um nome e os três `FutureWarning`, que o
  passo 21 já para.

O checker recusa o padrão de `bytes`, o `re.Scanner` e o `scanner`, que o
stub não tem.

##### O `I32` no WASM

Como a seção "Os inteiros de máquina" decidiu, o `Rep::I32`, o
`Array[I32]` e as linhas do `I32` na tabela entram no commit que compila
o código do 21 pela primeira vez, junto com o `import re`.

##### Um nome da biblioteca por um módulo

O pygments escreve `import pygments.regex as re` e depois `re.compile`,
`re.MULTILINE` e `re.Match`, que o `regex.py` importa do `re`. Hoje o
compilador recusa ler, por um módulo do programa, um nome que esse módulo
importa da biblioteca. Com `from math import sqrt` em `m.py`, o `m.sqrt`
dá "a name that a module imports", e o `from m import sqrt` dá "an import
of a name that a module imports". Um commit antes do `re` faz a leitura
seguir o import até o nome da biblioteca, e o teste usa o `math`.

A recusa do `m.sqrt` está no `module_attribute` do `modules.rs`, e a do
`from m import sqrt` no `followed`. Uma sonda de 10/dez mostrou que a
chamada `m.sqrt(4)` e a constante `m.pi` dão a mesma recusa do
`module_attribute`, e o teste tem as duas. O `math_call` e o
`math_constant` recebem o nome do import pelo `imported_member`, e o
commit faz o `imported_member` seguir o import do módulo também. O
pygments lê o `re.Pattern` e o `re.Match` em anotações que o CPython
avalia, como `RULES: re.Pattern = ...` no corpo de uma classe do
`tnt.py`. Essas leituras passam pelo `type_reads` do `class.rs` e pelo
`module_type_check` do `modules.rs`, que só aceitam o que o `resolve` dá.
O `module_type_check` segue o import até o nome da biblioteca no commit
4, com o `re.Match` e o teste dele, porque o `math` não tem classe.

##### Os testes

- Cada regra da camada do `sre.c` e do `re/__init__.py` da lista acima tem
  um teste que compara com o CPython.
- As flags: o `print`, o `repr`, o `str` e o f-string de um membro, de uma
  união, de um bit sem membro com e sem membro junto, do zero e do `~`,
  um f-string com especificação, o `type`, um membro num `int`, `re.I is
  re.IGNORECASE` e o `flags` de um `Pattern`.
- O cache: `re.compile('a') is re.compile('a')`, os dois casos de 599
  padrões da seção do cache, e o `==` e o valor do `hash` de dois
  `Pattern`s iguais que o `re.purge` separa.
- O `repr` de um `Pattern` com o `(?i)` no texto, com um bit sem membro e
  com um texto de 300 caracteres, e o de um `Match` de 300 caracteres.
- Os tracebacks pela função do `re.sub` e pelo `ValueError` do `_compile`,
  e o `Limit` de um `IndexError` do `\g<nome>` pelo `Pattern.sub` que
  ninguém pega, ao lado de um `IndexError` do programa que segue igual.
- O fuzz compilado. Um `fuzz_program.py` em `compiler/tests/re/` escreve
  um programa com os padrões do `patterns.generate`, sem a sopa, e guarda
  só os padrões em que o motor do prelude, no CPython com os intrínsecos
  de mentira, fica abaixo do limite de leituras em todo texto. O programa
  chama o `match`, o `search` e o `fullmatch` com `pos` e `endpos`, o
  `finditer`, o `split` e o `sub`, e escreve as posições, o `lastindex` e
  o `lastgroup`. O `finditer`, o `split` e o `sub` entram no fuzz com os
  commits 6 e 7. O teste compila o programa com o `WasmGc`, roda no deno
  e compara com o CPython. São 300 padrões por padrão, e um número maior
  roda uma vez antes do commit.

##### As medidas

- O tempo. Um teste com nome no `measure.rs` roda no V8 um lexer de
  Python simples, com algumas dezenas de padrões sobre um texto grande, e
  compara com o CPython. Ele roda também com o `wasm-opt`.
- O despacho do `_match`. O commit da medida olha no `.wat`, com e sem o
  `wasm-opt`, se as cadeias de `==` viram `br_table` e se as constantes
  do `re_constants` viram constantes. Depois mede uma cópia à mão com
  literais no lugar das globais. Se a diferença passar de 10% do tempo, a
  mudança volta para o usuário antes de entrar.
- O tamanho de `import re; print(re.match('a', 'a'))`. O corpus não
  importa o `re`, e o tamanho dele não muda.

##### Os commits

1. `compiler: load the re modules of the prelude only on import re`
2. `compiler: read a library name through a module that imports it`,
   com o `m.sqrt`, o `m.sqrt(4)`, o `m.pi` e o `from m import sqrt`.
3. `engine: accept import re in the check of the wasmgc backend`. O
   backend chega ao `check_file_keeping_db`, ao `check_file_doctests` e
   ao `annotation_check`, e com o `WasmGc` o checker deixa passar o
   `import re` do typeshed, que o compilador recusa até o commit 4. Um
   backend que só passasse pelas funções seria um parâmetro que nada lê.
   O `check_file` e o check em memória passam o `RustPython`. O
   `in_memory_project_at`, o `OverlaySystem::new` e o `write_into`
   recebem o backend no commit 4, com o stub.
4. `all: accept import re with the wasmgc backend`, com o `re.py` do
   prelude, o `compile`, o `match`, o `search` e o `fullmatch`, o `Pattern`
   e o `Match` sem o `expand`, o cache, a exceção do `re_parser.py` e do
   `re_compiler.py` que para com o `Limit`, o stub, o `re` no engine e no
   `MODULES`, o braço do `re` no `expr.rs`, o `type_name` e o módulo `re`
   no `Builtins.of`, o stub no projeto dos doctests, com um teste do
   `spython test --backend wasmgc` de um arquivo com `import re`, e o
   `re.Match` numa anotação lida por um módulo do programa. O que o
   compilador precisava para o `re.py` veio antes, em nove commits:
   1. `compiler: pass keyword arguments to a method of a prelude copy`
   2. `compiler: raise an exception class of a module of the prelude`
   3. `compiler: call a prelude class with the defaults of its __init__`
   4. `compiler: lower the __hash__ of a prelude class for hash`
   5. `compiler: read a function of a prelude module as a value`
   6. `compiler: load a prelude module after the globals it reads`
   7. `compiler: read typing.overload in a module of the prelude`
   8. `compiler: let a file of the program hide a module of the library`
   9. `compiler: lower the I32 of the intrinsics as a wasm i32`

   O que a implementação decidiu:
   - O `T` de `Pattern[T]` e `Match[T]` é apagado para o valor uniforme,
     como toda variável de tipo de classe genérica do prelude. O `groups`
     e o `groupdict` têm sobrecargas genéricas, mas a implementação de
     cada um não é genérica (`default: object = None`), porque um método
     genérico chamado sem o argumento que liga a variável para o
     compilador.
   - O `type_name` dá `re.Pattern`, `re.Match` e `re.PatternError`, e o
     `__repr__` do `Raisable` tira o módulo do nome, como o
     `BaseException_repr` do CPython.
   - A exceção do parser que nada pega para pelo método
     `__spython_stops__` do `Raisable`, que dá `False`, e que o
     `PatternError` troca pelo seu campo `parsed`. Um campo novo no
     `Raisable` mudava a forma de toda exceção, e o prefixo `__spython_`
     já é reservado, então nenhum método do aluno o encontra.
   - O `Item` do `re_parser.py` ganha um `__hash__` com o `^` dos campos.
     O `hash` de uma tupla não cabe no `int` de 31 bits, e todo `[a-z]`
     parava o programa.
   - Um arquivo do programa com o nome de um módulo da biblioteca, de
     qualquer módulo e não só do `re`, esconde o módulo, como o checker o
     lê, e cai na recusa de um arquivo com o nome de um módulo do
     CPython.
   - O fuzz compilado passa as flags como `int`, não como `(?i)` no
     padrão.
   - O `pattern` do `match`, do `search`, do `fullmatch` e do `compile` é
     só um `str`. Um `Pattern` como argumento entra no commit 7.
   - O `_digits` e o `_lookbehindgroups` do `re_parser.py` saem do laço
     do `_parse` porque o checker dá `Unknown` ao tipo de um lugar que o
     laço atribui, e o lint `dynamic-type` recusava a leitura. O
     `PENDING.md` guarda o caso.
   - O `re.error` passa no check pelo `error = PatternError` do stub, mas
     o compilador o recusa até o commit 5, que lê uma global do `re.py` a
     partir do programa.
   - O `a.re.compile(...)`, com o `re` lido por outro módulo, e o `from
     typing import Pattern` são recusados. A sonda confirmou que o ty
     resolve o ciclo do `typing.pyi`: `p: Pattern[str] = re.compile('a')`
     passa no check.
5. `compiler: declare the RegexFlag of re as an IntFlag`, com o
   `@global_enum` e as globais das flags no stub. Entram também o braço do
   `lower_expr` que lê uma global do `re.py` a partir do programa, e o
   teste de enum antes do braço do `rep_of` das cópias do prelude.
6. `compiler: add finditer, findall and split to re`, com o
   `must_advance`.
7. `compiler: add sub, subn and expand to re`, com o `expand_template` e
   os quadros do `re/__init__.py`.
8. `compiler: add escape and purge to re`
9. `compiler: measure the re engine in V8`
10. No porte do pygments, o `regex.py` vira um módulo comum e o
    `regex.pyi` sai, com o `tests/test_regex.py`, que compara o stub com
    o `__all__`. O `markup.py` chama `re.findall(r'\blang=("|\'|)(\w+)(\1)',
    attr)` nas linhas 1023 e 1066, com três grupos, e lê o
    `lang_match[-1][1]`. No CPython o item é uma tupla, com o `regex.pyi` de
    hoje é um `str`, e com o `re` do prelude a chamada para com o `Limit`.
    O commit troca as duas por um laço sobre o `finditer` com o
    `group(2)`.
11. `docs: record what step 23 decided`, no fim desta seção.

##### O que os commits 5 a 10 decidiram

O commit 5 virou três. O `1a18fcf7` dá ao prelude o `prelude_imports`
para um `from` de um módulo do prelude, o `0af361ff` declara o
`RegexFlag`, e o `a9aff7b8` lê o `re.error`, o `re.PatternError`, o
`re.Pattern` e o `re.Match` como valores. O commit 7 virou quatro. O
`76edc3e5` aceita um `Pattern` como padrão das funções do `re`, com os
quadros do `re/__init__.py`, o `849d9b64` move o `library_frame` para o
`lower/library.rs`, o `05e49a7f` estreita o resultado de uma sobrecarga do
prelude, e o `d1add481` traz o `sub`, o `subn` e o `Match.expand`.

- Os membros do `RegexFlag` têm os valores do `SRE_FLAG_*` como
  literais, porque o compilador toma um literal como valor de um membro. O
  `@global_enum` do prelude faz o papel do `__str__ = object.__str__` e do
  `_numeric_repr_ = hex` da classe do CPython. O `str` de um membro é o
  `repr`, e os bits sem membro saem em hexadecimal.
- Um membro de um `Enum` de um módulo do prelude é um valor uniforme
  também no prelude, como no programa. Uma conta com uma flag que passou
  por um parâmetro `int` dá o resultado do CPython, e a linha
  `isinstance(flags, RegexFlag)` do `_compile` não faz falta.
- O `re.error` e o `re.PatternError` são o objeto que o `type` dá para a
  exceção, achado pelo nome que o `type_name` da classe dá, como uma
  classe de C tem um objeto só no CPython. O `except re.error` funciona,
  mas o `isinstance(e, re.error)` é recusado, como o `isinstance` com
  outra classe que não tem lowering.
- O `split` dá `list[str | None]`, como o typeshed, por escolha do
  usuário.
- O `Match.group` com um grupo dá `str | None` na implementação, e o
  `read_as_checked` estreitava só um valor uniforme. Com o `05e49a7f`, ele
  estreita também um `str | None` e um `object | None` para o tipo que o
  checker dá à chamada, e `m.group().upper()` passa.
- O `_compile_template` não usa o `lru_cache` do CPython, porque a chave
  dele é o `Pattern`, que não tem `hash`. O cache fica no próprio
  `Pattern`, num `dict` pelo modelo, com no máximo 128 modelos, o
  `maxsize` do CPython. Um `sub` sem `\` usa o modelo como texto, sem
  passar pelo parser.
- Um `PatternError` do modelo que ninguém pega para o programa, como as
  outras exceções do `re_parser.py`. O `IndexError` do `\g<nome>` e a
  exceção da função do `sub` têm os quadros do CPython.
- O fuzz com 3000 padrões passa dos 10 s que o teste dá ao wasmtime, e
  as rodadas de 3000 do commit 6 e do fim do passo, já com o `sub`,
  foram comparadas à mão. A do fim do passo deu 144000 linhas iguais às
  do CPython, em 23 s no wasmtime.
- O commit 10 foi feito pela metade. O `markup.py` troca o `findall` pelo
  laço sobre o `finditer`, mas o `regex.pyi` e o `tests/test_regex.py`
  ficam. O portão 2 do porte roda o `spython check`, que usa o
  backend RustPython e recusa o `import re`. Sem o `.pyi`, o `regex.py`
  falha no portão. O usuário escolheu em 11/dez manter o `.pyi` até o
  portão checar com o backend wasmgc.

As medidas do `measure_re`, com o lexer de 24 regras sobre 4000 cópias da
amostra, deram cerca de 475 ms no deno, 560 ms no deno depois do
`wasm-opt` e 655 ms no CPython. O `wasm-opt` deixa o lexer mais lento. Uma
cópia à mão do `re_engine.py` com literais no lugar das globais do
`re_constants` deu de 463 a 474 ms, uma diferença de cerca de 2%, abaixo
dos 10% do plano, e o motor ficou como está. O módulo de `import re;
print(re.match('a', 'a'))` tem 198558 bytes.

#### A entrada e saída

O programa escreve `import sys`, também no nível 5 e só com o `wasmgc`. O
ty não deixa um `sys.pyi` próprio tomar o lugar do typeshed, e o tipo de
`sys.stdout` lá tem `Any`. Por isso o compilador aceita só o `sys.argv` e
as chamadas diretas `sys.stdin.read()`, `sys.stdout.write(s)` e
`sys.stderr.write(s)`, e um lint recusa o resto. O fim com um código é o
`raise SystemExit(n)`, que já existe.

- O `spython run` passa a aceitar argumentos depois do arquivo, e
  `argv[0]` é o caminho do script.
- UTF-8 inválido na entrada lança o `UnicodeDecodeError` do CPython.
- O módulo só importa as funções do WASI que usa, e o `tests/wasi.ts`
  ganha o `args_get` e o `fd_read`.

Os arquivos do `latexminted` ficam para depois.

#### O passo 24

O desenho segue o do `re`. Um `sys.py` no prelude tem o que o programa
usa, e carrega só quando o programa tem `import sys`. O compilador leva
cada uma das quatro formas a um nome desse módulo:

- `sys.argv` é a global `argv` do `sys.py`, uma `list[str]`. Como toda
  global do prelude, ela ganha valor na função de carga do `sys.py`, que o
  `prelude_global` cria só quando o programa lê a global. A lista é uma
  só, como no CPython, então `sys.argv.pop(0)` muda a lista que a próxima
  leitura vê.
- `sys.stdin.read()` chama a função `read_stdin` do `sys.py`.
- `sys.stdout.write(s)` e `sys.stderr.write(s)` chamam `write_stdout(s)` e
  `write_stderr(s)`, que devolvem `len(s)`, como o `TextIOWrapper.write`.

O ty dá aos três fluxos o `TextIO` do typeshed, e o compilador não baixa
esse tipo. Por isso o braço do `sys` olha a forma da expressão, e não o
tipo dela.

O caminho é o do `re`. O `sys` entra no `MODULES` do `stmt.rs`, e o
`prelude::load` troca o `re: bool` pelos módulos que o programa importa,
para carregar o `sys.py` só com `import sys`. O `library_global` ganha o
braço `"sys"`, que dá a global `argv` e recusa `stdin`, `stdout`, `stderr`
e todo outro nome como valor. As duas chamadas não passam pelo
`library_member`, porque o `imported_member` só reconhece `nome.atributo`,
e o `func` de `sys.stdin.read()` é `sys.stdin.read`. Elas ganham um braço
na chamada, antes do `self.call(call)` do `expr.rs`, para um `func` que é
`X.read` ou `X.write` com `X` igual a `sys.stdin`, `sys.stdout` ou
`sys.stderr`, pelo `library_member` de `X`.

O tipo que o ty dá ao resultado não é o do `TextIO`. O typeshed declara
`stdin: TextIO | MaybeNone`, e `MaybeNone` é `Any`. Conferido com o
`reveal_type` no checker do spython: `sys.stdin.read()` é `str | Any`,
`sys.stdout.write("a")` é `int | Any` e `sys.argv` é `list[str]`. Sem
anotação, `y = sys.stdin.read()` faz `y.split()` ser `list[str] | Any`, e
o `Any` passa a todo valor que vem de `y`. Com `x: str =
sys.stdin.read()`, o `x` é `str`. O fork tira o `MaybeNone`, como diz a
seção das decisões, e os tipos passam a ser `str` e `int`.

##### O checker

Com o `WasmGc`, o `available_modules` ganha o `sys`. Um lint novo do
engine, `unsupported-sys-member`, só com o `WasmGc`, recusa todo uso do
nome `sys` que não seja uma das quatro formas: `sys.exit`, `sys.stdout`
como valor, `sys.stdin.readline()`, `print(..., file=sys.stderr)` e
`import sys as s`. O `from sys import argv` também é recusado. A mensagem
lista as quatro formas. Com o `RustPython`, o `sys` segue no
`unavailable-module`. O `available_modules` não olha o nível, então o
`sys` vale em todo nível, como o `re` e o `math`.

O lint reconhece o módulo pelo tipo que o ty dá ao nome, um
`Type::ModuleLiteral` do `sys`, como o `TypeCheckingNames` do
`checker.rs` já faz, e não pelo texto `sys`. Assim uma variável `sys` do
programa fica fora, e um `import sys` dentro de uma função vale como o do
topo. O `import sys as s` e o `from sys import ...` são recusados no
`Stmt::Import` e no `Stmt::ImportFrom`, ao lado do `check_module`. O
visitor não dá o pai de uma expressão, então o lint olha de cima. Num
`Expr::Call` ou `Expr::Attribute` de uma das quatro formas, ele não visita
o nome `sys` de dentro, e todo outro `Expr::Name` com o tipo do módulo é
recusado.

Sem a mudança no fork, o `dynamic-type` também age nas quatro formas.
Numa sonda com um stub `out: TextIO | Any` ao lado do programa, o
checker do spython recusou `m.out.write("a")` no `m.out`, com
`Expression has type TextIO | Any`, e recusou `s: str = m.read()` com
`read() -> str | Any`. Então o `sys.stdin` e o `sys.stdout` das formas
aceitas caem no `dynamic-type`, com anotação ou sem. Por isso o fork
tira o `| MaybeNone` dos três fluxos, como diz a seção das decisões.

O compilador recusa as mesmas formas, com um `Unsupported`, para o caso de
um programa que chegue sem o lint. Os testes do compilador não são esse
caso. O `compile` do `main.rs` checa com o `RustPython`, que recusa o
`import sys` no `unavailable-module`, e o `compile_ignored` só deixa
passar o `ignore-comment`. Os testes do `sys` vão pelo `compile_file` e
pelo `run_file`, que checam com o `WasmGc`, como o `re_module.rs`. O
`Unsupported` vem do braço `"sys"` do `library_global`, que recusa todo
nome que não seja `argv`.

##### A saída

O `write_stdout` chama o intrínseco `write`, o mesmo do `print`, então o
`print` e o `sys.stdout.write` dividem o buffer, como dividem o
`TextIOWrapper` no CPython. O `sys.stderr` do CPython tem
`line_buffering`. Uma escrita com `\n` ou com `\r` esvazia o buffer
inteiro, e o resto espera o fim do programa ou uma escrita assim. O `\r`
foi conferido no CPython 3.13.5 com `os._exit`. O `write_stderr` escreve
no buffer do `stderr` que o traceback já usa e esvazia o buffer só quando
o texto tem `\n` ou `\r`. O fim do programa já esvazia esse buffer, pelo
`exit` do `host.rs`.

O intrínseco `write_err` não serve. O `Expr::WriteErr` chama o
`host.to_stdout` depois de escrever, e o `to_stdout` sempre chama o
`flush_stderr`. O `write_stderr` pede um intrínseco novo,
`write_err_line(text)`, com uma função nova do `Host` que volta ao
`stdout` e chama o `flush_stderr` só quando a escrita teve `\n` ou `\r`.
O ramo do `stderr` do `write_char` passa a marcar isso, como o global
`newline` marca no `stdout`.

##### A entrada

Um intrínseco novo, `read_stdin_bytes() -> Array[I32]`, lê o descritor 0
com o `fd_read` até o fim, um byte em cada item. O `fd_read` lê em pedaços
na área `SCRATCH` do `host.rs`, e cada pedaço vai para o array, que cresce.
O lowering do intrínseco tira o array do tipo do resultado, como o
`array_new`. O `read_stdin` do `sys.py` decodifica o UTF-8 em Python, pelo
`builder_new`, e devolve o texto. O `read_stdin` não guarda estado. Uma
segunda leitura chama o `fd_read` de novo, que dá `""` depois do fim de um
pipe, como no CPython. Num terminal, o CPython lê de novo depois do
Ctrl-D, e o spython também. O `stdin` do CPython no Linux não traduz
`\r\n`, e o `sys.py` também não.

O `argv` vem de dois intrínsecos, `arg_count() -> int` e `arg_bytes(i) ->
Array[I32]`, e o `sys.py` monta a lista com o mesmo decodificador. O
`args_get` escreve os argumentos na memória a partir do `free` do `Host`,
que cresce pelo `host::reserve`, como no `parse` do `float.rs`. O wasmtime
e o deno só passam argumentos em UTF-8 válido, então o decodificador
nunca lança no `argv`.

O decodificador segue o `utf-8` do CPython, que marca o maior prefixo
válido de uma sequência, como o Unicode recomenda. Os erros e as
mensagens, conferidos no CPython 3.13.5:

- `ab\xff` dá `'utf-8' codec can't decode byte 0xff in position 2:
  invalid start byte`;
- `ab\xe0\x80z` dá `byte 0xe0 in position 2: invalid continuation byte`;
- `ab\xed\xa0\x80`, um surrogate, dá o mesmo `invalid continuation byte`;
- `ab\xe2\x82` no fim dá `bytes in position 2-3: unexpected end of data`;
- `ab\xe2\x82z` dá `bytes in position 2-3: invalid continuation byte`,
  com `end` 4;
- `ab\xc3` no fim dá `byte 0xc3 in position 2: unexpected end of data`;
- `ab\xc0\x80`, a forma longa do `\0`, dá `byte 0xc0 in position 2:
  invalid start byte`, porque `0xc0`, `0xc1` e `0xf5` a `0xff` nunca
  começam uma sequência;
- `ab\xf4\x90\x80\x80`, acima de U+10FFFF, e `ab\xf0\x80\x80\x80` dão
  `byte 0xf4` ou `0xf0 in position 2: invalid continuation byte`, com
  `end` 3;
- `ab\xf0\x9f\x98` no fim dá `bytes in position 2-4: unexpected end of
  data`, e `ab\xf0\x9f\x98z` dá `bytes in position 2-4: invalid
  continuation byte`.

A posição conta bytes desde o começo da entrada, porque o `read()` sem
argumento decodifica tudo de uma vez. O `object` do erro é a entrada
inteira.

O erro só existe num locale UTF-8 de verdade, como `pt_BR.utf8` ou
`en_US.utf8`. Com os locales `C`, `POSIX` e `C.UTF-8`, o CPython 3.13.5 usa
o `surrogateescape` no `stdin` e troca o byte por um surrogate. O
`C.UTF-8` também, por ser um alvo da coerção do locale, o que foi
conferido com `sys.stdin.errors`. O spython segue o locale UTF-8 de
verdade, porque não tem surrogates. Os testes rodam o CPython com
`PYTHONIOENCODING=utf-8:strict`, que dá o mesmo erro e o mesmo traceback
em qualquer locale, e não depende de um locale instalado na máquina do
CI.

##### O `UnicodeDecodeError`

O `exceptions.py` ganha o `UnicodeDecodeError(UnicodeError)`, com
`encoding`, `start`, `end` e `reason`. O `object` do CPython é um `bytes`,
que o compilador não baixa. O `args` guarda no lugar dele um `Bytes` do
prelude, com o `type_name` `bytes` e o `__repr__` do `bytes` do CPython,
então `repr(e)` e `e.args` saem iguais:
`UnicodeDecodeError('utf-8', b'ab\xff', 2, 3, 'invalid start byte')`. Ler
`e.object` é recusado, porque o tipo dele é `bytes`. Um teste confere que
a leitura é recusada na compilação, e não vira um `AttributeError`.

O `Bytes` fica no `exceptions.py`, e não no `sys.py`. O `exceptions.py`
carrega sempre, e o `sys.py` só com `import sys`. O `type_name_of` do
`class.rs` usa o método `type_name` de uma classe do prelude, e é ele que
dá `bytes`. O `UnicodeDecodeError` ganha também o `__str__` do CPython,
com `byte 0x%02x in position %d` quando `end - start` é 1 e `bytes in
position %d-%d` nos outros casos, já que o `__str__` do `BaseException`
daria o `args` inteiro.

O traceback do CPython tem um quadro `File "<frozen codecs>", line 325,
in decode`, sem a linha do fonte, abaixo do quadro do programa. O
`library_frame` do `library.rs` ganha o braço `"sys"`, com uma tabela nova
em `cpython/`, ao lado da `FRAMES` do `cpython/re.rs`. O `library_site`
com o código vazio já escreve o quadro sem a linha. O quadro vale para a
função da tabela, e uma função do prelude fora dela tem o site
`Site::NONE`, sem quadro. Então o `raise` tem que estar no corpo da função
da tabela, a que decodifica, e não numa função que ela chama.

##### O WASI

O `Host::new` passa a receber o que o programa usa. Os imports têm que vir
antes de toda função, então o lowering diz antes, num campo do `Program`,
se o programa lê `sys.argv` e se lê `sys.stdin`. Só então o módulo importa
`args_sizes_get` e `args_get`, ou `fd_read`. O `fd_write`, o
`fd_fdstat_get` e o `proc_exit` seguem sempre. O `import_func` do
`module.rs` já falha com um import depois de uma função definida.

Quem liga o campo é o braço do intrínseco no `Lowering::intrinsic`, e não
a forma do programa. O lowering só baixa uma função do prelude quando
alguém a chama, e a função de carga do `sys.py` só quando o programa lê o
`argv`. Então o campo diz o que o módulo chama de fato. Um programa que só
escreve no `sys.stdout` não importa nada novo.

##### O CLI

O `spython run` e a forma curta aceitam argumentos depois do arquivo, e
todo argumento depois do arquivo vai ao programa, também um que começa
com `-`, como no CPython. O CLI usa o `bpaf`, e não o clap. Numa sonda
com o `bpaf` 0.9.27 do `Cargo.lock`, um `any(...).many()` depois do
`positional("FILE")` deu `spython f.py a -l 2 b` com o nível 2 e
`["a", "b"]` ao programa, porque um parser com nome acha a opção em
qualquer lugar da linha. Pôr o `any` antes do `level` na ordem do
`construct!` fez o `spython -l 2 f.py` tomar o `2` como o arquivo. Por
isso o `main` corta a linha antes do `bpaf`. Ele acha o arquivo, que é o
primeiro item depois do `run` opcional, das opções do `run` com os seus
valores e do `--` opcional, e passa ao `bpaf` só o que vem até o arquivo.
O resto vai ao programa. Um primeiro item que é o nome de outro comando,
como `check` ou `test`, segue sem corte. O `spython f.py --help` passa o
`--help` ao programa, como o `python3 f.py --help`. O CLI passa ao
wasmtime o `--argv0` com o caminho do arquivo como o usuário escreveu, e os argumentos depois do módulo. O
wasmtime 48 entrega esses argumentos ao `args_get` também com o
`--invoke _start`, o que foi conferido numa sonda. O `argv[0]` do CPython
é o caminho como foi escrito, e o do spython também. O `python3 a.py x -y
é`, o `python3 ./a.py` e o `python3 s24/../s24/a.py` dão `['a.py', 'x',
'-y', 'é']`, `['./a.py']` e `['s24/../s24/a.py']`.

O `execute` do `wasmgc.rs` guarda o `stderr` do wasmtime num pipe e o
escreve no fim, para trocar o erro de um programa que o wasmtime parou
por um traceback. Então, no terminal, o `sys.stderr.write` aparece
depois de toda a saída do `stdout`, com `\n` ou sem. O `line_buffering`
do `write_stderr` vale no wasmtime e no deno dos testes, e não no CLI.
Isso já vale hoje para o traceback, e o passo não muda.

Com o `rustpython`, o `import sys` é recusado, então os argumentos não têm
efeito. O CLI os recusa com uma mensagem que pede o `--backend wasmgc`,
para o usuário não achar que o programa os leu.

##### Os testes

- O `compiler/tests/wasi.ts` ganha o `args_sizes_get` e o `args_get`, com
  o `Deno.args` depois do módulo, e o `fd_read` do descritor 0 pelo
  `Deno.stdin.readSync`. O `argv[0]` do CPython é o caminho do `.py`, e o
  `.wasm` é outro arquivo. Então o `wasi.ts` recebe o `argv[0]` como o
  segundo argumento, e o `wasmtime_command` passa o `--argv0` com o
  caminho do `.py`.
- O `main.rs` dos testes de `run` ganha um `Input { args, stdin }`, que
  vai ao CPython, ao wasmtime e ao deno. O `same_as_cpython_with` compara
  as três saídas com a mesma entrada, com `PYTHONIOENCODING=utf-8:strict`
  no CPython. Hoje o `output_with_limit` deixa o processo herdar o `stdin`
  do teste. Ele passa a receber os bytes da entrada, abre o `stdin` com
  `Stdio::piped()` e escreve a entrada numa thread, que fecha o pipe no
  fim, como o `read_in_thread` faz com a saída. Um teste sem entrada passa
  um `stdin` vazio, e um programa que lê o `stdin` sem entrada não espera
  pelo terminal de quem roda os testes.
- Um arquivo `compiler/tests/run/sys_module.rs`:
  - `sys.argv` com zero e com dois argumentos, um deles com acento, e com
    `pop(0)`;
  - `sys.stdin.read()` com texto ASCII, com acentos, com `\r\n`, vazio, e
    lido duas vezes;
  - os erros de UTF-8 acima, sem captura e capturados, com `repr(e)`,
    `str(e)`, `e.args`, `e.start`, `e.end` e `e.reason`, e um
    `except ValueError`;
  - a leitura de `e.object` recusada na compilação;
  - `sys.stdout.write` misturado com `print` e com o `end=""`, e o valor
    que ele devolve;
  - `sys.stderr.write` com e sem `\n`, com `\r`, seguido de uma exceção
    sem captura. Com pipes separados, a hora do flush não aparece. O
    teste dela vai pelo `merges_as_cpython`, que junta as duas saídas num
    pipe só, com um `print` depois do `write`. O `write("x")`, um `print`
    e um `write("y\n")` dão `xy` antes da linha do `print` no CPython. O
    `merges_as_cpython` compila pelo `compile` e passa a ter uma variante
    pelo `compile_file`;
  - `x = sys.stdin.read()` sem anotação, seguido de `x.split()`, que
    confere que o tipo é `str`;
  - um módulo sem `import sys` que não importa o `fd_read` nem o
    `args_get`, conferido na lista de imports do módulo.
- Os testes do engine: o lint em cada forma recusada, com `sys` local,
  `import sys` dentro de função e `s = sys`, e o `sys` recusado com o
  `rustpython`.
- O `integration.rs` não serve, porque roda `run --level N arquivo` sem
  `--backend`, sem argumentos e sem entrada. Os testes do CLI vão para o
  `cli/tests/cli.rs`, que já tem o `run_with_stdin` e os testes do
  `--backend=wasmgc`. Eles cobrem `run` e a forma curta com argumentos,
  um `-l 2` e um `--help` depois do arquivo, que vão ao programa, o `--`
  antes do arquivo, a entrada pelo `stdin` e a recusa dos argumentos com
  o `rustpython`.

##### Os commits

0. No fork do ruff, o typeshed sem o `| MaybeNone` dos três fluxos, e
   aqui `all: take the ruff fork with the sys streams as TextIO`, com o
   `cargo update -p`.
1. `engine: accept import sys with the wasmgc backend`, com o lint. Ele
   vem antes dos commits do compilador, porque os testes do `sys` checam
   pelo `compile_file`, com o `WasmGc`. Depois dele, um `import sys` passa
   no checker e o compilador ainda o recusa no `import`, o que compila e
   não muda nenhum teste.
2. `compiler: read sys.argv in a program`, com o `sys.py`, o braço do
   `sys`, o `MODULES`, o filtro do `prelude::load`, os intrínsecos do
   `argv`, o decodificador sem os erros, o campo do `Program`, o
   `Host::new` com o `args_get`, o `args_get` do `wasi.ts` e o `Input`
   com os argumentos.
3. `compiler: add sys.stdout.write and sys.stderr.write`, com o
   `write_err_line` e a função nova do `Host`.
4. `compiler: add sys.stdin.read`, com o `read_stdin_bytes`, o `fd_read`
   no `Host::new` e no `wasi.ts`, e a entrada do `Input`.
5. `compiler: raise UnicodeDecodeError for invalid utf-8 in stdin`, com o
   `Bytes`, o `__str__` e o quadro do `codecs`.
6. `cli: pass the arguments after the file to the program`
7. `docs`, com o guia do usuário, o `AGENTS.md` e o que o passo decidiu.
8. No porte: `spython_pygmentize.py` na raiz, ao lado do
   `static_check.py`, que chama o `main` do `pygmentize` com
   `sys.argv[1:]`, a entrada e dois `Writer` sobre o `sys.stdout.write`
   e o `sys.stderr.write`, e termina com `raise SystemExit(code)`. Um
   arquivo dentro de `pygments/` não serve. O spython e o CPython
   procuram um import no diretório do arquivo, e lá não há um pacote
   `pygments`. Um `from .pygmentize import main` num arquivo rodado
   direto também falha no CPython. Cada `Writer` é uma classe com
   `def write(self, s: str) -> int`, que satisfaz o `write(self, s:
   str, /) -> object` do `Writer` do `formatter.py`. O commit 26 da
   lista de baixo não traz mais o script, só o teste.

A primeira versão tinha um commit só para o `Input` e o `wasi.ts`, e outro
só para o campo do `Program` e o `Host::new`. Os dois deixavam código sem
uso até o commit seguinte, e o `make check` roda o clippy com
`--all-targets -- -D warnings`, que recusa o `dead_code`. Cada parte entra
no primeiro commit que a usa.

##### O que os commits 0 a 6 decidiram

Os commits são o `aaf259c4` (0), o `3821cf5d` (1), o `14b6bcd1` (2), o
`56f4582f` (3), o `a81316bc` (4), o `e93f28f3` e o `51304bcc` (5) e o
`ef40f606` (6).

- O CPython esvazia o `stderr` e depois o `stdout` no fim do módulo,
  antes do traceback e do texto do `SystemExit`. O `Host` ganhou o
  `flush_io`, que faz o mesmo, e o `exc.rs` o chama nesses lugares, onde
  antes chamava só o `flush` do `stdout`. Sem isso, um `sys.stderr.write`
  sem `\n` saía depois do `stdout` e não antes, como no CPython.
- O `read_stdin_bytes` não lê em pedaços na `SCRATCH`. Ele lê em blocos
  de `BLOCK` bytes na memória a partir do `free`, que cresce pelo
  `reserve`, e dá o número de bytes, como o `args_bytes`. O `decode` lê
  cada byte da memória com o intrínseco `memory_byte`, sem copiar os
  bytes para um array, e só um erro copia os bytes para o `Bytes` da
  exceção. Com 20 MB de entrada, o pico de memória caiu de 194 MB para
  115 MB (o achado 14 do `/simplify`).
- O compilador chama o `__init__` de uma classe do `exceptions.py` com a
  tupla dos argumentos, e o prelude não aceita `isinstance` de um
  `object` com `int` nem com uma classe do prelude. Então o `__init__`
  do `UnicodeDecodeError` guarda o `args` e põe valores iniciais nos
  campos, e o `decode_error` do `sys.py` cria a exceção e põe os campos
  depois. A classe ganhou o campo `byte`, o byte em `start`, que o
  `__str__` escreve. O `__str__` não confere se `start` está dentro dos
  bytes, porque só o prelude cria a exceção.
- A classe não tem o campo `object`, então ler `e.object` é recusado
  como um atributo que o objeto não tem. O `Bytes` não tem o
  `type_name`, porque o programa só o vê pelo `repr(e)`.
- O checker recusa o `e.args` de toda exceção no `dynamic-type`, porque
  o typeshed dá `tuple[Any, ...]`. O teste não lê o `e.args`, e o
  `repr(e)` mostra o mesmo conteúdo.
- Uma chamada de uma classe do `exceptions.py` que não é exceção, como o
  `Bytes`, criava uma exceção. O braço do construtor no `call.rs` passou
  a filtrar o `exception_copy` pelo `is_exception_copy`, num commit
  próprio antes do 5.
- O `bare_file_shorthand_passes_level` do `cli.rs` passava o `--level`
  depois do arquivo. Ele passou a ir antes, porque depois do arquivo o
  `--level` vai ao programa.

##### O que a revisão mudou

O `/code-review` do passo achou 9 problemas, e cada correção é um commit
próprio:

- O `main` da CLI procurava o `--test-panic` com o `env::args` na linha
  toda. Um argumento do programa com esse nome entrava em pânico, e
  também um argumento ou um nome de arquivo que não é UTF-8. O `main`
  passou a ler a linha uma vez com o `args_os`, e a procurar a flag só
  antes do arquivo (`bc5351a1`).
- O `arg_bytes` chamava o `args_get` para cada argumento, e ler o
  `sys.argv` era quadrático: 20000 argumentos levavam 24 s. O
  intrínseco `args_bytes` dá os bytes de todos os argumentos numa
  chamada só, e o `sys.py` os separa em cada 0. Os mesmos 20000
  argumentos levam 0,22 s (`bf87b790`).
- O wasmtime recusa um argumento que não é UTF-8 com um erro dele, e o
  CPython guardaria os bytes com o `surrogateescape`, que uma `str` do
  compilador não guarda. A CLI recusa esse argumento antes do check, com
  um erro do spython (`359890eb`).
- O lint do `sys` só via um nome, e o `helper.sys.exit(3)` passava pelo
  check e parava no compilador com um erro sem lint. O lint acha agora
  toda leitura do módulo `sys` pelo tipo (`c2018708`).
- Um erro do `fd_read` contava como o fim da entrada. O `read_stdin` dá
  agora o erro do WASI, e o `sys.stdin.read()` lança o `OSError` dele na
  chamada, como uma escrita que falha. Com um diretório na entrada, o
  wasmtime dá `EISDIR` e o programa recebe o `IsADirectoryError`. O
  CPython para antes do programa, com um `Fatal Python error`. Uma
  entrada aberta só para escrita dá 0 bytes no wasmtime, sem erro, e o
  CPython lança `OSError` com o `EBADF`. As duas diferenças vêm do
  wasmtime e ficam (`5f17ec2f`).
- No pygments, o exemplo do `spython_pygmentize.py` ganhou o `-f latex`
  (`79c8cf86`). O `main` do `pygmentize` recebe agora uma função que lê
  a entrada e só a chama quando há código para colorir, e o `-S` e um
  erro de uso não esperam mais o fim da entrada (`12cba4d8`).

##### As decisões

O usuário decidiu em 11/dez:

- O fork do ruff tira o `| MaybeNone` de `stdin`, `stdout` e `stderr` no
  `sys/__init__.pyi` do typeshed. O tipo dos três vira `TextIO`, o
  `sys.stdin.read()` dá `str`, o `write` dá `int`, e o `dynamic-type` não
  age mais nas quatro formas. Isso entra como o commit 0, antes do
  commit do engine, com o `cargo update -p` do fork.
- O CLI recusa argumentos depois do arquivo com o `rustpython`, com uma
  mensagem que pede o `--backend wasmgc`.
- O `from sys import argv` é recusado, e só o `import sys` vale.
- O `import sys` vale em todo nível, como o `re` e o `math`. O "também
  no nível 5" da seção "A entrada e saída" quer dizer isso.

#### O passo 25

O passo resolve as recusas da seção "As recusas da medida do passo 19".
Um programa de cada forma foi rodado em 11/dez, no `6dddd28e`. A tupla
do `PSEUDO_TYPES` já compila e dá o resultado do CPython, porque o
`declare_var` junta os dois tipos e cada leitura usa o tipo que o ty dá
ali. As outras cinco continuam recusadas. Cada uma vira um commit, e o
`setdefault` e a tupla do atributo têm antes um commit de refatoração.

##### O `setdefault`

O `Dict` do `dict.py` não tem o `setdefault`, e o `copy_method_call`
recusa a chamada com "a call of this method" para qualquer chave, não só
para uma classe. O `get`, o `pop` e o `d[k] = v` com uma classe como
chave já funcionam.

O CPython 3.13 procura a chave uma vez só e, se não a acha, ocupa um
lugar vazio. O `insert` do `Dict` chama o `find` de novo, então um
`setdefault` feito de `find` e `insert` chamaria o `__eq__` duas vezes
numa colisão de hash. Um commit antes tira o fim do `insert` para um
método `insert_new(key, h, value)`: a troca de tabela de uma chave que
não é `str`, o `resize` quando falta espaço, o `empty_slot` e a escrita,
sem o `find`. O `insert` chama o `find` e depois o `insert_new`. O
`setdefault` entra no `Dict`, em Python, ao lado do `pop`:

```python
def setdefault(self, key: K, default: V) -> V:
    h = hash_of(key)
    ix = self.find(key, h)
    if ix >= 0:
        return array_get(self.value_array, ix)
    self.insert_new(key, h, default)
    return default
```

O `hash` uma vez só, o `__hash__` que lança e a busca que recomeça
quando o `__eq__` muda o `dict` já vêm do `hash_of` e do `find`. A forma
de um argumento só, `d.setdefault(k)`, vale num `dict[K, V | None]`. O
`copy_method_call` põe `None` no lugar de um argumento que falta quando
o default do parâmetro não é um literal.

O teste `a_call_of_a_method_that_the_prelude_lacks_is_unsupported` do
`dict.rs` usa o `setdefault` como exemplo e passa a usar só o `set.pop`.
Os probes `dict_methods`, `dict_of_lists` e `l0_dict_call` saem do
`EXPECTED` do `probes.rs`, se passarem a dar o resultado do CPython.

##### O `for` com `else`

O `always_returns` do `flow.rs` não tem braço para o `for`, e o braço do
`while` só olha o `while True`. Os dois passam a valer quando nenhum
`break` sai do laço e o `else` sempre retorna:

```rust
ast::Stmt::For(f) => !breaks(&f.body) && always_returns(&f.orelse, never, suppresses),
ast::Stmt::While(w) => {
    !breaks(&w.body)
        && (constant_truth(&w.test) == Some(true)
            || always_returns(&w.orelse, never, suppresses))
}
```

O `breaks` já pula o corpo de um laço de dentro e visita o `else` dele,
onde um `break` sai do laço de fora, e pula os `def` e as classes. Um
`break` dentro de um `try` com `finally` continua recusado, pelo
compilador e pelo ty. O emissor já aceita um corpo cujo fim não é
alcançado, como o de uma função que termina num `while True`, então só a
conferência muda. O ty recusa com `invalid-implicit-return` uma função com `break`
no `for`, e os testes de recusa levam o `ty: ignore`.

##### A tupla fixa no atributo da base

O `class_attributes` do `class.rs` junta o rep de `Sub.tokens = ("a",
"b")` com o `Tuple[str]` que a base declara, e o `join` dá `Uniform`. A
leitura `self.tokens` tem o tipo da base no ty, e o `coerced` recusa
passar de `Uniform` para `Tuple[str]`. A variável do módulo não tem esse
problema porque o ty dá a cada leitura o tipo do que está guardado, e
num atributo o ty dá sempre o tipo da base.

A conversão já existe. O `converts` do `tuple.rs` responde se uma tupla
comum vira outro rep de tupla, e o `variable_takes` do `vars.rs` já o
usa. No `class_attributes`, quando a base declara o atributo e o corpo
não o anota, um valor cujo rep `converts` para o rep declarado fica com
o rep declarado, e o `assign_default` o converte pelo `coerce`. A troca
é feita em cada valor, antes de juntar os valores do corpo. Assim duas
tuplas fixas de tamanhos diferentes no mesmo corpo também viram o rep da
base. A busca do rep da base, hoje dentro do fecho `attribute`, vira uma
função pequena que os dois lugares usam, num commit antes. Um
`NamedTuple` continua sem conversão, como no `converts`.

A atribuição `self.tokens = ("a", "b")` num método de `Sub`, o
`Sub.tokens = ("x",)` depois da classe e a leitura de `Sub.tokens` pela
classe já funcionam. Só a leitura por um valor do tipo da base é
recusada.

##### O `int()` de uma união

O `int()` e o `float()` só aceitam um `Rep::Uniform` que é uma união de
números, pelo `number.as_int` e `number.as_float` do prelude. O `str |
int` cai no braço que recusa. O `split_call` do `expr.rs` já separa uma
união por tipo com o `union_reps` e o `by_reps_as`, com o `bool` antes
do `int`, mas só para os consumidores de iteráveis e o `len`. O valor é
calculado uma vez, pelo `Substitute::Once`, e o site de cada braço é o
da chamada.

O `int`, o `float`, o `abs` e o `round` de um argumento só passam pelo
mesmo caminho quando o argumento não é uma união de números. O `float`
divide o braço do `Uniform` com o `int`, e o `abs` e o `round` têm o
mesmo caso, um objeto com `__abs__` ou `__round__` numa união com `int`.
Cada braço baixa a chamada de novo, com o argumento num rep só: no
`int`, o `str` vai ao `int_of_str`, o `int` e o `bool` ao `int_value`, o
`float` ao `FloatAsInt`, e um objeto ao `__int__` ou `__index__`. A
união de números continua no prelude, e o braço do `Uniform` continua
recusando o que nenhum braço aceita. O ty recusa o `abs` e o `round` de
`str | int`, e o `int(x, base)` só recebe `str`, então nenhum dos dois
precisa da separação.

Uma união `A | B` de classes com uma base comum tem o rep
`Object(Base)`, que o `split_call` não separa. O `int(x)` continua
recusado quando só as subclasses definem o `__int__`, e o caso vai para
o `PENDING.md`.

##### O `in` num `Iterable`

O `contains` do `expr.rs` manda um valor estrutural ao
`structural_method` com o `Method::Contains`, menos quando o tipo é
`Iterable` ou `Iterator`. Esses dois caem no braço final, que só aceita
`str`. A exclusão existe porque o `contains_arm` do `structural.rs` só
sabe chamar o `__contains__` ou o `contains_object` de uma classe do
prelude, e um `Iterable` pode ser qualquer classe:

- Uma classe do programa, só com `__iter__` ou com `__contains__`
  próprio, faria o `object_method` entrar em pânico.
- Os iteradores do prelude (`Map`, `Zip`, o gerador, `StrIter`) herdam o
  `__contains__` do `Iter`, que não tem o `contains_object`.
- Um `DictItems` vai ao `pair_contains_arm` pelo `ItemsView` da chamada,
  e não pela classe.
- O `Set`, o `FrozenSet` e o `DictItems` não têm o `contains_object`.
  Com o tipo `Iterable`, toda classe que o programa cria ganha um braço,
  então um `set[str]` criado em qualquer lugar do programa faria o
  `object_method` entrar em pânico.
- O `may_reach` dá `false` para o `Contains`, porque o `gives_items`
  deixa o `Contains` sem os `types`. Um braço que devolve `None` vira
  `Unreachable` sem recusa.

O `contains_arm` passa a seguir a ordem do `PySequence_Contains` do
CPython:

1. Um `str` usa o `str_contains`, que procura uma substring, como hoje.
2. Uma classe do prelude com `__contains__` ou `contains_object` usa o
   método, como hoje. Isso cobre `dict` (as chaves), `set`, `list`,
   `tuple` e `range`. O braço confere que o método existe antes de
   chamar o `object_method`, para que o `expect` dele não seja
   alcançado.
3. Um `DictItems` usa o `pair_contains_arm`, escolhido pela classe.
4. Uma classe do programa com `__contains__` o chama pelo
   `call_special`, como o `special_contains` do `expr.rs` já faz.
5. O resto pega o iterador pelo braço do `Method::Iter`, o `program_arm`
   ou o `iter_arm`, e chama o `__contains__` do `Iter`, ou o
   `contains_object` quando o rep do `T` não guarda o valor. Um gerador
   é consumido até o item achado, como no CPython.

Um braço que não aceita o valor, como um `x` de rep `Uniform` num
`__contains__` do programa que pede `str`, devolve `None` com o padrão
`.ok()` do `program_arm`, e não um erro. O `Iter`, o `Set`, o
`FrozenSet` e o `DictItems` ganham o `contains_object(self, x: object) ->
bool`, como o do `List`. O do `DictItems` dá `False` para um valor que
não é uma tupla de dois itens, como o `dictitems_contains` do CPython. O
`Contains` num `Iterable` ou `Iterator` passa a ter o tipo dos itens nos
`types`, para que o filtro `may_widen` do `may_reach` valha nele. Depois
a exclusão do `Iterable` e do `Iterator` sai do `contains`.

Um `__contains__` do programa que não dá `bool` já é recusado no `def`,
e uma classe só com `__getitem__` não chega a um `Iterable`, porque o ty
a recusa. Por isso nenhum dos dois casos precisa de braço.

##### Os testes

Cada commit traz testes `same_as_cpython` com `indoc!`:

- `dict.rs`: o `setdefault` com chave `str`, com uma classe, com o
  `cls` de um `classmethod`, com uma lista como valor que recebe
  `append`, com o default `None`, e com uma colisão de hash e um
  `__eq__` que escreve algo, que o CPython chama uma vez só.
- `loops.rs`: o `for` com `else` que retorna, a forma do `modula2.py`
  (dentro de um `if` cujo `else` retorna), o `while` com `else`, e um
  `for` com um laço de dentro que tem `break`. O
  `a_function_that_may_end_without_a_return_is_unsupported` do
  `functions.rs` ganha um `for` com `break` e `else` que retorna, e um
  `for` cujo laço de dentro tem `else: break`, que continuam recusados.
- `classes.rs`: a subclasse com a tupla fixa, a leitura por um parâmetro
  `b: Base`, a leitura por `Sub.tokens`, uma leitura no corpo da
  subclasse depois da atribuição, uma base com a anotação e sem valor,
  itens que são objetos, uma subclasse de subclasse, e duas atribuições
  de tamanhos diferentes no mesmo corpo.
- `union.rs`: `int` de `str | int` com `True`, de `str | float`, o
  `float` de `str | float`, o `int` de `A | str` com `__int__`, o `abs`
  de `A | int` com `__abs__`, o `round` de `A | int` com `__round__`, o
  `get_int_opt` do `util.py`, e o traceback do `ValueError` de `int("x")`
  pela união.
- `iterators.rs`: um parâmetro `Iterable[str]` que recebe uma lista, uma
  tupla, `"xaby"` (com `"ab" in`, uma substring), um `dict`, um `set`, um
  gerador (com o que sobra dele depois do `in`). Também um
  `Iterator[int]`, um `Iterable[object]` com `d.items()` e um valor que
  não é par, um `set[str]` criado em outro lugar do programa, e o
  `duplicates_removed` do `util.py`.
- `user_iterators.rs`: o `in` num `Iterable[str]` que recebe uma classe
  só com `__iter__` e uma classe com `__contains__` que escreve algo.

##### As medidas

O `measure_corpus` roda antes do primeiro commit, para a base, e depois
dos commits do `for` e do `in`, que mudam o código gerado:

```
cargo test --release -p compiler --test run measure_corpus -- --ignored --nocapture --test-threads 1
```

O `in` ganha um braço para cada classe iterável do programa, e o
pygments cria muitas. O tamanho do módulo com todos os lexers é medido
antes e depois do commit do `in`, com o porte do pygments em
`12cba4d8`. Um módulo temporário na raiz do porte, fora do commit,
importa cada módulo de `pygments/lexers`, e o
`spython --backend wasmgc` o compila. O mesmo módulo confere, depois do
último commit, que o porte inteiro compila. A compilação para na
primeira recusa, então uma recusa que vier depois das seis volta ao
usuário antes de virar commit.

##### A adenda: as duas recusas da compilação do porte

Depois do commit 7, o módulo com todos os lexers parou em duas recusas
que a seção do passo 19 não tinha. O usuário decidiu em 12/dez que as
duas entram no passo, como os commits 8 a 10.

A primeira desmente a frase do começo do passo. O `PSEUDO_TYPES` só
compila dentro do próprio `_postgres_builtins.py`. O `sql.py` lê
`_postgres_builtins.PSEUDO_TYPES`, e o `module_attribute` recusa com "a
variable of a module with values of two types". O `note_type` anota o
tipo de cada valor de uma variável de módulo. A primeira atribuição dá
uma tupla fixa de `str`, e a segunda dá
`tuple[str, ...]`. A rep não separa uma `list[int]` de uma `list[str]`,
e é por isso que dois tipos diferentes são recusados. Uma tupla fixa
cujos itens têm todos um tipo `X` é, porém, também um valor de
`tuple[X, ...]`. O commit 9 faz o `note_type` anotar `tuple[X, ...]`
para uma tupla fixa não vazia de itens de um só tipo `X`, sem olhar
dentro de uma lista, de outro tipo ou dos próprios itens. A normalização
vem depois do `without_literals`, então uma tupla de literais `str` ou
de membros de um mesmo `Enum` também vira `tuple[X, ...]`. Depois dela,
o `note_type` tira os tipos repetidos do que anota. A comparação de
hoje junta o tamanho da lista e o `contains`, e a normalização faz de
`tuple[str] | tuple[str, str]` dois `tuple[str, ...]`. Sem tirar os
repetidos, uma variável com `("a",) if c else [1, 2, 3]` e depois
`("b",) if c else ("b", "c")` passaria. O leitor do ciclo, cujo tipo
não tem a lista, recebe a lista e para num trap de cast no `len`, como
mostrou o protótipo com a normalização. Um leitor cujo tipo é
`tuple[X, ...]` e que recebe a tupla fixa converte o valor, como num
ciclo de imports em que o leitor roda antes da segunda atribuição. Na
ordem inversa, o ty dá ao leitor do ciclo o tipo da tupla fixa, e o
`checked_variable` para o programa com "the tuple has another length
than its type", um limite, não um resultado errado. Duas tuplas fixas
de tamanhos diferentes passam a ser aceitas, e o leitor do ciclo que
recebe a outra para com "the variable of the module has a value of
another type than the checker gives it", também um limite. As formas
foram rodadas em 12/dez com o protótipo da árvore, que compara os pares,
e de novo com a normalização num worktree, que deu o resultado do
CPython também para uma tupla de tuplas, uma tupla de membros de um
`Enum`, um tipo `tuple[str, ...] | None` e uma leitura dentro de uma
função do outro módulo. Uma tupla com itens de tipos diferentes continua
recusada. A tupla vazia também, porque não tem um tipo de item para a
normalização. Aceitá-la ao lado de qualquer `tuple[X, ...]` seria uma
regra à parte, e o porte não precisa dela.

A segunda é `map(re.escape, xs)`, em cinco lugares do `basic.py`. Uma
função do `re` lida como valor cai no `module_global`, que só procura
uma variável do módulo do prelude, e a recusa é "this name of re". O
commit 10 faz o `re_global` dar, para um `def` do módulo `re` do
prelude, o valor da cópia que o `prelude_func` dá, pelo `value_of`,
depois da leitura do import. O `unit.defs` tem só os `def` do topo do
módulo, então um método de mesmo nome, como o `match` do `Pattern`, não
entra. Um `def` que tem `*args` ou `**kwargs` recusa como no
`named_value`, com "a function with *args or **kwargs as a value". O
`re.py` de hoje não tem nenhum, mas o valor de um teria o parâmetro da
tupla. O caminho também atende `from re import escape` seguido de
`map(escape, xs)`, `from re import escape as e`, e `m.escape` quando o
módulo `m` do programa faz `from re import escape`. O protótipo deu o
resultado do CPython com `map`, com `sorted(key=re.escape)`, com
`re.escape is re.escape`, com o `NameError` de uma leitura dentro de uma
função que roda antes do `import re`, com um parâmetro
`Callable[[str], str]` e com uma variável anotada com esse tipo. O valor
de cada `def` do `re` do prelude compila sem pânico. O que não cabe
continua recusado:

- Um consumidor cujos parâmetros não batem com os do prelude, como
  `map(re.compile, xs)`, cujo `pattern` é `str | Pattern[str]`, recusa
  com "a function whose parameters differ from the items".
- Uma variável sem anotação que guarda a função, como `f = re.escape`,
  recusa com "a variable of this type". O tipo que o ty dá a ela é o
  `def` do typeshed, que nenhuma função do compilador tem, e o `f =
  re.purge`, que não é genérico, recusa da mesma forma.
- O `print(re.escape)` recusa como o de uma função do programa.
- O `m.re.escape`, com `import re` no módulo `m`, recusa com "this
  expression".

Um default do prelude é um `Fill::Literal`, que o
`trailing_defaults` não conta, então o valor de uma função com default
exige todos os argumentos e o consumidor recusa os que faltam. Um
parâmetro `Callable` com menos parâmetros, como o de `app(re.compile,
s)`, recusa com "an argument of this type". Uma
função do `math` é um intrínseco em Rust sem `def`, e o valor dela
precisaria de um invólucro para cada uma. O pygments não lê nenhuma, e
o caso vai para o `PENDING.md`. O teste
`a_function_of_the_library_through_a_module_is_no_value` do
`modules.rs` continua valendo, com o `sqrt`.

Os testes:

- `modules.rs`: o `PSEUDO_TYPES` lido de outro módulo, com `join` e
  `len`; o ciclo de imports em que o leitor roda entre as duas
  atribuições, nas duas ordens, uma com o resultado do CPython e outra
  com o limite; duas tuplas fixas de tamanhos diferentes, com o limite
  no ciclo; uma tupla de tuplas e uma tupla de membros de um `Enum`, com
  o resultado do CPython; e, entre os recusados de
  `a_use_of_a_module_outside_what_the_compiler_covers_has_its_own_message`,
  uma tupla fixa de `str` e `int` seguida de `tuple[str, ...]`, e
  `("a",) if c else [1, 2, 3]` seguida de `("b",) if c else ("b",
  "c")`, o caso dos tipos repetidos.
- `re_module.rs`: `map(re.escape, xs)`, `map(escape, xs)` depois de
  `from re import escape`, `from re import escape as e`, `sorted(xs,
  key=re.escape)`, `re.escape is re.escape`, um parâmetro
  `Callable[[str], str]` que recebe `re.escape`, o `NameError` de uma
  função que lê `re.escape` antes do `import re`, `m.escape` lido de um
  módulo `m` que faz `from re import escape`, e os casos recusados da
  lista acima.

A retirada dos repetidos vem num commit próprio, o 8, antes da
normalização, porque também vale sem ela: dois literais de tupla
diferentes já dão hoje tipos repetidos depois do `without_literals`. O
revisor achou ainda um problema que já existe e que a adenda não causa.
Com `v = 7`, `import b` e depois `v = "s" if c else [1, 2]` no módulo
`a`, o `len(a.v)` do `b` no ciclo para num trap de cast em vez de um
limite, porque o `checked_variable` não testa a união. Ele é conferido
depois do commit 10 e corrigido num commit próprio se a correção estiver
ao alcance, ou vai para o `PENDING.md`.

O módulo com todos os lexers é compilado de novo depois do commit 10,
sem os contornos no porte, e a medida do corpus roda depois dos três
commits.

##### Os commits

1. `compiler: split the store of a new key out of Dict.insert`
2. `compiler: add setdefault to the Dict of the prelude`
3. `compiler: accept a for or while whose else always returns`
4. `compiler: look up the rep of a base attribute in a function`
5. `compiler: convert a fixed tuple to a tuple attribute of the base`
6. `compiler: split int, float, abs and round of a union by type`
7. `compiler: lower x in an Iterable by __contains__ or iteration`
8. `compiler: drop repeated types in the note_type of a variable`
9. `compiler: note a fixed tuple of one item type as tuple[X, ...]`
10. `compiler: lower a function of re as a value`

#### O passo 26

O passo é o commit 26 da lista do pygments: um teste ignorado que roda
o `pygmentize` do porte compilado e compara a saída com a do CPython.

Hoje o porte não compila com o `--backend wasmgc`. O `pygments/regex.pyi`
está ao lado do `regex.py`, e o compilador recusa o import com "an import
of a module with a stub". O `.pyi` ficou no commit 10 do passo 23 porque o
portão 2 do porte roda o `spython check`, que usa o backend RustPython e
recusa o `import re`. Em 12/dez, numa cópia do porte em `12cba4d8` sem o
`.pyi`, o `spython --backend wasmgc spython_pygmentize.py -l python -f
latex` com o `pygments/token.py` na entrada deu os mesmos 69428 bytes que
o CPython 3.14. A compilação levou 45 s com o binário de debug. O usuário
escolheu em 12/dez dar o `--backend` ao `check`, e não rodar o teste numa
cópia sem o `.pyi`.

##### O `check` com `--backend`

O comando `check` ganha a opção `--backend`, com o mesmo `backend_arg` do
`run` e do `test` e o mesmo padrão `rustpython`. O `check_file` do engine,
que hoje fixa o `Backend::RustPython`, ganha o parâmetro `backend`, e a
CLI escolhe o backend pelo nome, com o `invalid_backend`, como o `run` e o
`test` fazem. Com `wasmgc`, o `available_modules` deixa passar o `re` e o
`sys`, o `check_sys_names` roda, e o `re.pyi` do engine entra quando o
programa não tem um `re.py` seu. Um teste de `cli/tests/cli.rs` confere
que `check --backend wasmgc` aceita um `import re` que o `check` sem a
opção recusa.

##### No porte

O `check-static.sh` roda o portão 2 com `check --backend wasmgc -l 5`, e
o comentário do topo do script muda junto. O `regex.pyi` e o
`tests/test_regex.py` saem, e o `regex.py` fica como um módulo comum, que
importa do `re` e define o `group`. A docstring dele e o item 1 do
`PLANO-spython.md` deixam de falar do `.pyi`. Nada mais no porte lê o
`.pyi`. O `pytest` e os três portões continuam verdes.

O `check-static.sh` confere que o `target/release/spython` é do commit do
`PIN`. Por isso o binário de release é compilado no commit 1 antes do
commit do porte, que troca o `PIN` para ele. Se o `/code-review` reescrever
o commit 1, o `PIN` muda de novo num commit próprio do porte.

O compilador ainda recusa o `latexminted/_system.pyi` com "an import of
a module with a stub". O portão 2 só checa, e o `spython_pygmentize.py`
não importa o `latexminted`, então isso não afeta este passo.

##### O teste

O teste fica em `compiler/tests/run/pygments.rs`, com `#[ignore]`, e lê o
porte em `../pygments`, ao lado deste repositório, como o `corpus.rs` lê
o `na-programacao`. Sem o diretório, ele escreve que o porte falta e que
o teste não roda, e retorna. Ele escreve também o commit do porte, que o
`git rev-parse HEAD` dá, porque o resultado depende dele.

O teste canoniza o caminho do `spython_pygmentize.py` e o usa nos dois
lados, para que um traceback dê o mesmo caminho. Ele compila o script uma
vez, pelo `compile_file`, e escreve os bytes do módulo no arquivo que o
`deno_command` lê. Para cada arquivo de entrada de `tests/examplefiles`, o
deno roda o módulo com `-l <diretório> -f latex` e o arquivo na entrada
padrão. O nome do diretório é o alias do lexer, como no `conftest.py` do
porte. O CPython 3.14, pelo `cpython_314_command`, com
`PYTHONIOENCODING=utf-8:strict` como o `same_as_cpython_with`, roda o
mesmo script com os mesmos argumentos. O 3.14 é preciso porque o porte
deixa as anotações sem avaliar, e o 3.13 lança `NameError` no corpo de
`_TokenType`. O teste compara a saída padrão, a de erro e o código de
saída. Os arquivos rodam em paralelo, pelo `each_file` do `corpus.rs`, e
cada rodada tem 60 s. Um arquivo que passa do limite para o teste com o
nome dele. As diferenças se juntam, e o teste falha no fim com a lista
delas, para que uma rodada mostre todas.

As entradas são os arquivos de cada diretório de `tests/examplefiles`,
sem os `*.output` e sem o `__pycache__`, e o `conftest.py` do topo fica
de fora. São 672 arquivos em 457 diretórios, conferidos com o `git
ls-files` em 12/dez. Todos são UTF-8, e o porte tem o alias de cada
diretório. Quarenta têm `\r`. O CPython 3.14 no Linux guarda o `\r` e o
`\r\n` na entrada padrão, e o `read_stdin` do `sys.py` também. O teste
roda também `-S default -f latex`, que escreve as definições do estilo.

O wasmtime fica de fora, porque o deno é o alvo e cada rodada leva o
tempo de compilar o módulo no Cranelift. Uma diferença que o teste achar
vira um commit de correção no compilador, se estiver ao alcance, ou uma
linha no `PENDING.md` e uma pergunta ao usuário.

O teste roda num alvo novo, `make test-pygments`, com `cargo test
--release -p compiler --test run pygments -- --ignored --nocapture`. O
`make test-images` o pula com `--skip pygments`, porque só a compilação
do porte leva uns 45 s em debug. O alvo roda no fim de cada passo do
porte. O usuário decidiu assim em 12/dez. As medidas são do commit 27.

##### A revisão

Dois revisores leram o rascunho em 12/dez. Um conferiu cada afirmação no
código e rodou o porte sem o `.pyi` numa cópia. O outro procurou o que
sobrava e o que faltava. Eles corrigiram as contagens, que incluíam o
`__pycache__` e o `conftest.py`: não há arquivo fora do UTF-8 nem
diretório sem alias. Também acrescentaram o caminho canônico do script, o
`PYTHONIOENCODING`, a escrita do `.wasm`, as rodadas em paralelo com
limite, o porte que falta e o commit dele, o binário de release antes do
`PIN` e o `check_file` com o parâmetro. A lista das medidas foi para o
commit 27.

##### Os commits

1. `cli: add --backend to the check command`
2. No porte: `Check with the wasmgc backend and drop regex.pyi`, com o
   `PIN` novo.
3. `compiler: compare pygmentize with CPython`
4. As correções que o teste pedir, um commit para cada uma.

##### O que entrou

O passo foi feito em 12/dez, de `56ea5c4f` a `c231a835`. O commit 1 é o
`a5f62b0a`, e o porte está em `e3d43241`, com o `PIN` nele. O commit 3 é
o `0d253ef1`, e vem depois de dois refactors do teste, o `each_file` que
devolve qualquer valor e o `deno_command_of`. No porte em `e3d43241`, os
672 arquivos e o estilo deram a mesma saída padrão, a mesma saída de erro
e o mesmo código de saída que o CPython 3.14, e o commit 4 não teve
correção. O `/code-review` achou 6 problemas, todos corrigidos: a rodada
que passa do limite vira uma diferença da lista em vez de parar o teste, a
diferença mostra o fim da linha, o nome do backend passa pelo
`backend_of`, o `AGENTS.md` diz que o `test-images` pula o teste, a ajuda
do `--backend` diz para que backend é o programa, e os arquivos vêm do
`git ls-files`. O `/simplify` deu 6 itens, e 5 entraram: o
`output_within`, o `--skip` pelo nome exato, o `compileall` antes das
rodadas, a ordem só pelo `each_file` e a primeira linha diferente pelo
`take_while`. O `compileall` levou o teste de 95,7 s para 74,5 s, numa
rodada de cada, com o cache do CPython vazio.

#### O passo 27

O passo é o commit 27 da lista do pygments: as medidas do `pygmentize`
compilado, conferidas com os dois alvos desta seção. Um é o módulo abaixo
de 20 MB. O outro é um `pygmentize` mais rápido que o do CPython, com o
tempo de começar incluído. O segundo alvo vale para cada uma das três
entradas abaixo.

##### A medida

Um teste novo, `measure_pygmentize`, fica no `measure.rs`, com o
`#[ignore]` das outras medidas, e lê o porte como o `pygments.rs`. Sem o
porte, ele escreve que o porte falta e retorna. Ele escreve o commit do
porte e mede:

- o tempo de uma chamada do `compile_file` do `spython_pygmentize.py`,
  com o `--release` do comando do `measure.rs`, e o tamanho do módulo em
  bytes. O `compile_file` roda o checker antes de compilar, e o tempo o
  inclui, ao contrário do `measure_corpus`;
- a rodada mais curta de [`RUNS`] no deno e no CPython 3.14, pelo
  `shortest`, de três entradas: `-S default -f latex`; `-l python -f
  latex` com o `pygments/lexers/python.py` do porte na entrada, com 55
  KB; e `-l wikitext -f latex` com o
  `tests/examplefiles/wikitext/article_france.wikitext`, o maior dos
  exemplos, com 339 KB.

O `-S default` mede o começo: o `pygmentize.py` importa o
`lexers/_static.py` e o `styles/_static.py`, então os dois lados carregam
todos os lexers antes de escrever o estilo. No deno, cada rodada conta o
começo do deno, a leitura do módulo e a compilação dele pelo V8, porque o
`wasi.ts` passa os bytes ao `WebAssembly.instantiate` e nada guarda o
código compilado entre um processo e outro. O deno guarda o `wasi.ts`
transpilado no cache dele, e a primeira rodada, que o transpila, não é a
mais curta. No CPython, a rodada conta o começo do interpretador, com o
`site`, e a leitura dos `.pyc`.

O teste escreve o módulo num arquivo seu, `measure_pygmentize.wasm`, e
roda o deno pelo `deno_command_of`, com o caminho canônico do script,
como o `pygments.rs`. O CPython roda pelo `cpython_314_command`, com o
`PYTHONIOENCODING=utf-8:strict` do `pygments.rs`, depois do mesmo
`compileall`, para que a rodada não conte a compilação para `.pyc`: o
`-B` do `command_of` só impede que o CPython escreva o cache, e ele lê o
que o `compileall` escreveu. A entrada padrão vai pelo fecho que o
`shortest` recebe, que abre o arquivo a cada chamada e o passa com o
`Stdio::from(File)`, porque um `File` lido até o fim não serve à rodada
seguinte. O `shortest` não muda. O `-S default` recebe o `Stdio::null()`,
para não herdar a entrada do `cargo test`.

O `shortest` joga fora a saída e só confere o código de saída, e o
`pygments.rs` não compara o `python.py`, que não está entre os exemplos.
Por isso, antes de medir, o teste roda cada entrada uma vez nos dois
lados e confere que eles escrevem o mesmo, pelo `difference` do
`pygments.rs`, que passa a ser `pub(super)`. A saída vai para o
`/dev/null`, como nas outras medidas. Os dois lados guardam a saída num
buffer, e o tamanho dela pesa pouco ali; num terminal ou num pipe o
custo seria outro, e não entra na medida.

O comentário do topo do `measure.rs` passa a citar o `pygmentize`. O
tempo total do `make test-pygments` vem de uma rodada dele no fim, depois
da medida.

##### O registro

Os números vão para este plano, numa seção "As medidas do porte" depois
desta, com o commit do porte e a máquina descrita só pelo número de
núcleos. Se um alvo não for atingido, a seção diz por quanto, e o que
fazer volta ao usuário. O `wasm-opt` segue de fora, como a seção "O que
fica de fora" diz.

##### Os commits

1. `compiler: measure the compiled pygmentize against CPython`
2. `plans: record the measures of the pygments port`

Os dois tomam o lugar do item 27 da lista, que diz `docs`: as medidas vão
para o plano, e o guia do usuário não muda neste passo.

#### As medidas do porte

Medidas em 12/dez, com o porte em `e3d43241` e o compilador em
`c2da7ddb`, numa máquina de 20 núcleos, pelo `measure_pygmentize` no
`--release`. O commit 1 é o `c2da7ddb`, depois de dois refactors do
`pygments.rs`: o `port` e o `cache` saem do teste, e o `commands` sai do
`difference`.

| Medida | spython | CPython 3.14 |
|---|---|---|
| Tamanho do módulo | 16914121 bytes | |
| Compilação, com o checker | 7861 ms | |
| `-S default -f latex` | 575 ms | 105 ms |
| `-l python`, `pygments/lexers/python.py` | 764 ms | 201 ms |
| `-l wikitext`, `article_france.wikitext` | 906 ms | 569 ms |

O teste do passo 26 levou 52 s no `make test-pygments`, e o alvo inteiro
levou 5 min 17 s, com a compilação do teste no `--release`.

O primeiro alvo foi atingido: o módulo tem 16,9 MB, abaixo dos 20. O
segundo não foi: o `pygmentize` compilado é mais lento que o do CPython
nas três entradas, 5,5 vezes no `-S default`, 3,8 vezes no `python.py` e
1,6 vezes no `wikitext`. A conta a seguir é inferida dos números, sem
medida própria. O `-S default` quase só começa, e a diferença dele, 470
ms, é a maior parte da dos outros dois. Tirado o tempo do `-S default` de
cada lado, o `python.py` leva 189 ms no deno e 96 ms no CPython, e o
`wikitext` leva 331 ms no deno e 464 ms no CPython. O começo, com a
compilação do módulo pelo V8 e o corpo dos módulos, é o que falta medir
em partes. O que fazer volta ao usuário.

##### O começo em partes

Medido em 12/dez, com o módulo do `measure_pygmentize` do compilador em
`c2da7ddb`, numa máquina de 36 núcleos, com deno 2.9.8 e CPython 3.14.
As partes vêm de uma cópia do `wasi.ts` com marcas de tempo e do
`--trace-wasm-compilation-times` do V8, numa rodada do `-S default`, que
levou cerca de 810 ms; o CPython levou 200 ms. A leitura do módulo levou
22 ms, a compilação pelo `WebAssembly.compile` 50 ms e a instância 2 ms.
Do `_start` até a primeira escrita, foram 727 ms, e o Liftoff, que
compila cada função na primeira chamada, levou 598 ms deles. Só o corpo
do `lexers/_static.py` levou 290 ms de Liftoff: a função tem 338 KB e
1213 locais, e 1206 deles guardam o topo da pilha de `repr`, um em cada
`try`, que o `begin_try` toma com o `local` e não devolve. Cada `import`
do corpo abre um `try`. Que o custo do Liftoff cresce com o número de
locais vezes os pontos de desvio da função é inferido, e o `wasm-opt`
abaixo o confirma.

O `wasm-opt` 132, com `-O3 --closed-world`, levou 83 s e 907 MB, e deu
um módulo de 15,4 MB. Com `--no-inline='*'` antes do `-O3`, levou 12 s e
492 MB, e deu 14,9 MB. No segundo, o corpo do `_static.py` ficou com 278
KB, 68 locais e 34 ms de Liftoff, e o Liftoff do começo caiu para 271
ms. O `wasm-ctor-eval` não roda no módulo: ele não achata a memória que
os segmentos passivos dos literais `str` usam. As rodadas, a mais curta
e a mediana de 10, em ms, com a mesma saída nos quatro:

| Entrada | spython | `-O3` | `-O3` sem inline | CPython 3.14 |
|---|---|---|---|---|
| `-S default` | 864 / 872 | 771 / 797 | 489 / 501 | 201 / 205 |
| `python.py` | 1113 / 1131 | 1050 / 1064 | 746 / 748 | 427 / 435 |
| `wikitext` | 2020 / 2098 | 2080 / 2104 | 1763 / 1781 | 1774 / 1799 |

#### O passo 28

Status: done em 12/dez/2026, no ab69498b. Antes, reviewed: dois revisores (subagentes) leram o rascunho. Um
conferiu cada afirmação contra o emissor e rodou os programas: achou o
topo velho que o handler do módulo, o do exemplo e o do `SystemExit` veem
hoje, que vira teste, o zerar do `begin_example` e os comentários que a
mudança torna falsos, e corrigiu o custo em bytes e o par de funções. O
outro conferiu a semântica do CPython 3.14 e os testes: pediu o
empilhamento antes do `try_table`, o `tuple_repr` entre os usuários do
`DuringRepr`, os programas inteiros dos testes, os casos da dataclass,
da tupla e do `RecursionError` pego, a lista completa dos testes que
seguem verdes e as medidas pelo mesmo meio da tabela acima.

O passo tira os locais que cada `try` toma para o topo da pilha de
`repr`, que a seção acima mostra serem quase todos os locais do corpo do
`_static.py`. A mudança só entra se for simples e ficar num lugar; se
não for, o código fica como está.

##### Por que o `try` guarda o topo

A pilha de `repr` é a lista ligada do global que o `repr_stack` do
`Reprs` guarda, que o `Expr::DuringRepr` empilha antes do `repr` de um
campo e desempilha depois, e que o `Expr::InRepr` percorre para escrever
`...` num ciclo. Um `__repr__` que lança sai do `DuringRepr` de fora sem
desempilhar, e o objeto desse `DuringRepr`, a lista ou a dataclass, fica
na pilha. Por isso o `Reprs::begin_try` com `keep`, que só o
`bound_body` não pede, guarda o topo num local novo, e o `Reprs::catch`
o devolve ao global antes do handler. O `Reprs::begin_example` zera o
topo antes de cada exemplo de docstring pelo mesmo motivo.

Os outros que pegam a exceção não devolvem o topo: o handler do módulo,
o do exemplo e o do `SystemExit`. Este programa termina com `KeyError:
O(b=Bad)` no CPython e com `KeyError: ...` no spython, porque o handler
do módulo escreve o traceback com `o` ainda na pilha, com o CPython
3.14.10 e o spython de `e6826f3d`:

```python
from dataclasses import dataclass


class Bad:
    def __init__(self) -> None:
        self.o: object = None
        self.raised = False

    def __repr__(self) -> str:
        if not self.raised:
            self.raised = True
            raise KeyError(self.o)
        return 'Bad'


@dataclass
class O:
    b: Bad


bad = Bad()
o = O(bad)
bad.o = o
print(repr(o))
```

##### A troca por um temporário não serve

Tomar o local com o `temp` e devolvê-lo no `catch` reaproveita o local,
mas quebra o `try` de um gerador. O `yield` guarda no objeto do gerador
os temporários em uso, e a volta os restaura depois de passar de novo
pelo começo do `try`, que leu o topo da hora da volta. O topo restaurado
passa a ser o da primeira entrada. Com a troca, este programa escreve
`...` na segunda linha, e o CPython escreve `Outer(inner=inner)` nas
duas:

```python
from dataclasses import dataclass
from typing import Iterator


def gen() -> Iterator[int]:
    while True:
        try:
            yield 1
            raise ValueError("x")
        except ValueError:
            pass


g = gen()


class Inner:
    def __repr__(self) -> str:
        next(g)
        return "inner"


@dataclass
class Outer:
    inner: Inner


o = Outer(Inner())
print(repr(o))
next(g)
print(repr(o))
```

Com as três últimas linhas trocadas por `next(g)` e dois
`print(repr(Outer(Inner())))`, o gerador começa fora do `repr` e volta
dentro dele, e a troca para com `null reference` no wasmtime. Hoje os
dois dão o resultado do CPython, porque o local novo não é temporário e
não volta com o `yield`.

##### A mudança

O `DuringRepr` desempilha também quando uma exceção passa por ele, como
o `finally` do `recursive_repr` do `reprlib`, que a dataclass usa, e o
`Py_ReprLeave` no caminho de erro do `list_repr` do CPython. O
`push_repr` fica antes do `try_table`, e só o valor fica dentro dele,
para que uma exceção antes do empilhamento não desempilhe o objeto de
outro `repr`. O `catch` desempilha e lança de novo a mesma exceção com o
`throw` da tag, como o `reraise` sem sítio, e não pelo `raise`, que
trocaria o contexto. O local do sítio não muda, e o handler de fora
acrescenta o frame uma vez, como hoje. O valor não tem `yield` nem
desvio para fora, e cada `DuringRepr` de dentro desempilha antes de
lançar, então o nó do topo é sempre o deste `DuringRepr`.

Então nenhum `__repr__` que lança deixa objeto na pilha, e:

- o `begin_try` perde o parâmetro `keep`, o `catch` perde a devolução do
  topo, e o `OpenTry` sai, porque fica só com o `Try` do `exc.rs`, que
  os quatro chamadores passam a usar;
- o `begin_example` do `Reprs` deixa de zerar o topo e passa a só chamar
  o do `exc.rs`;
- o handler do módulo, o do exemplo e o do `SystemExit` deixam de ver um
  topo velho;
- os comentários do `Expr::DuringRepr` no `ir.rs`, do `begin_try` e do
  `catch` do `Reprs`, e dos testes do `try_except.rs` e do
  `doctests.rs` que falam do handler que tira o objeto da pilha passam a
  dizer que o `DuringRepr` o tira.

O valor do `DuringRepr` é sempre `str`, como o `during_repr` do
`intrinsics.pyi`. O `safe_last_line` do `exc.rs` já monta a mesma
forma: um bloco do `str`, um bloco do `PAYLOAD` e um `try_table` do
`str`. Duas funções novas do `exc.rs`, ao lado do `begin_try`, abrem o
`try_table` e o fecham com o `throw`, e o `safe_last_line` passa a usar
as duas se a forma for a mesma. Duas do `Reprs` empilham e abrem, e
fecham e desempilham nos dois caminhos; o `push_repr` e o `pop_repr`
ficam privados. A estimativa é de umas 40 linhas a menos e 40 a mais.

O `try_table` custa uns 30 bytes em cada `DuringRepr`, com o segundo
`pop_repr`. O `DuringRepr` está no `repr` de uma dataclass, no
`tuple_repr` de cada forma de tupla com item que não é primitivo e no do
prelude (`list`, `dict` e as views, `tuple`, `set`). Cada `try` perde
quatro instruções e um local, uns 11 a 15 bytes. A medida diz o saldo.

##### Os testes

- Um teste do `try_except.rs` compila duas vezes o programa abaixo, com
  um e com 50 `try` iguais no corpo do módulo, e confere que a soma dos
  locais que as funções declaram, pelo `get_locals_reader` do
  `wasmparser`, é a mesma nos dois. A função `declared_locals` fica no
  `main.rs`, ao lado do `struct_news`. Hoje o segundo declara 49 a mais,
  como um revisor mediu, e o teste é visto falhando assim.

  ```python
  from dataclasses import dataclass

  @dataclass
  class P:
      x: int

  s = input()
  print(repr(P(1)))
  try:
      n = int(s)
  except ValueError:
      n = 0
  ```

- O programa do `KeyError` acima vira um teste do `dataclasses.rs`, pelo
  `same_as_cpython`. Ele é visto falhando hoje.
- Os dois programas do gerador viram testes do `generators.rs`, o
  `a_generator_resumed_outside_a_repr_leaves_no_object_in_it` e o
  `a_generator_resumed_inside_a_repr_finds_the_stack_whole`. Os dois
  passam hoje e são vistos falhando com a troca por `temp`, aplicada por
  um momento. Eles guardam contra a volta dela.
- O `a_handler_takes_the_object_whose_repr_raised_out_of_the_reprs`
  ganha um caso com uma dataclass `D(o: Once)` e um com a tupla
  `(Once(), 1)`, cada um com o `print` no `try` e outro depois.
- Um teste novo do `dataclasses.rs` pega o `RecursionError` do `repr` de
  uma lista ligada de 600 nós e escreve depois o `repr` do nó 595 passos
  abaixo, que o CPython escreve inteiro.
- Seguem verdes: o
  `a_handler_takes_the_object_whose_repr_raised_out_of_the_reprs` do
  `try_except.rs`; o `an_example_catches_an_exception` e o
  `an_example_after_an_exception_in_a_repr_writes_the_whole_repr` do
  `doctests.rs`; o `a_generator_raises_inside_a_repr` e o
  `a_generator_in_a_try_goes_on_in_a_repr` do `generators.rs`; e, pelos
  frames do traceback que passa pelo `DuringRepr`, o
  `a_deep_repr_raises_recursion_error` e o
  `a_field_without_init_moves_the_lines_of_the_methods` do
  `dataclasses.rs`, o
  `print_writes_the_arguments_before_a_list_whose_repr_raises` do
  `list.rs`, o `the_repr_of_a_field_of_a_named_tuple_raises` do
  `named_tuple.rs` e o `a_recursion_through_repr_raises_recursion_error`
  do `recursion.rs`.

##### As medidas

O antes é o commit de onde o passo parte, numa `git worktree`, e o
depois é o commit 1, os dois com o `measure_pygmentize` no `--release`.
Numa worktree com `target` compartilhado, os arquivos do compilador são
tocados antes de medir, para não medir um artefato velho. Dos dois
módulos:

- o tamanho, e o número de locais e de `DuringRepr` do corpo do
  `_static.py`, pelo `wasm-tools print`;
- na mesma máquina de 36 núcleos da seção acima, sem outra carga, com o
  deno 2.9.8 e o CPython 3.14.10: as três entradas pelos comandos do
  `commands` do `pygments.rs`, dez rodadas de cada pelo `hyperfine`, a
  mais curta e a mediana; e o Liftoff do corpo do `_static.py` e o do
  começo, pelo `--trace-wasm-compilation-times` do V8.

Também o tamanho do corpus e do nível 0, o `measure_try` e o
`measure_print` do `measure.rs`, antes e depois. Os números vão para a
mensagem do commit 1 e para uma linha nesta seção.

Os números: o módulo vai de 16914121 a 16881615 bytes, e o corpo do
`_static.py` de 1213 a 7 locais, com 211 `DuringRepr`. As medianas do
`hyperfine` vão de 905 a 577 ms no `-S default` (CPython 208), de 1130 a
819 ms no `python.py` (CPython 444) e de 2161 a 1804 ms no `wikitext`
(CPython 1850). O Liftoff do corpo do `_static.py` vai de uns 285 a 19
ms, e o do começo de uns 596 a 324 ms. O corpus vai de 1464658 a 1463624
bytes, e o nível 0 de 28758/29258/12585 a 28744/29244/12571. Os módulos
do `measure_try` e do `measure_print` mudam de -40 a +49 bytes, e rodam
de 2 a 7% mais rápido depois, com o antes rodado primeiro: não pioram.

##### Os commits

1. `compiler: pop the repr stack where an exception leaves a repr`, com
   os testes.
2. `plans: record the measures of step 28`

#### O passo 29

Status: done em 12/dez/2026, no 9f725999. Antes, reviewed: dois
revisores (subagentes) leram o rascunho. Um conferiu cada afirmação
rodando as ferramentas no módulo de depois do passo 28: trocou a linha
de trace citada, que não era deste módulo, por uma real; achou as linhas
do TurboFan, com outro formato; mostrou que um `--v8-flags` depois do
`wasi.ts` vai para o programa, e que o `DENO_V8_FLAGS` serve; que o
`shortest` joga fora a saída que o trace usa; que o `declared_locals`
conta um programa inteiro, não um corpo; que o `--no-liftoff` segue
preguiçoso; e que o deno não tem símbolos, e o `--prof` não separa o
Liftoff. O outro leu o desenho: pediu a execução medida sem a
compilação, pelo `--no-wasm-lazy-compilation`; as pausas do coletor; uma
linha "sem conta" na tabela; a mediana de dez rodadas em cada marca; as
marcas de tempo no repositório, que o usuário pôs no próprio `wasi.ts`,
sob uma variável de ambiente; as contagens lidas do módulo e não fixas
no teste; a falha em toda linha que não se lê; o TurboFan como trabalho
de fundo; rodadas em quatro núcleos; a função que cria os literais `str`
nomeada; e mudanças fora do compilador entre as saídas. Tirou o
`--no-liftoff` e a comparação por módulo com o `-X importtime`, que não
tinha lado do deno.

O passo mede de novo o começo do `pygmentize` compilado, em partes,
depois do passo 28, e acha a maior parte que sobra. Ele não muda o
compilador: o que fazer com a parte maior volta ao usuário, como no
passo 27. Depois do passo 28, a mediana do `-S default` é 577 ms, contra
208 ms do CPython, e o Liftoff do começo leva uns 324 ms dela. O resto
não tem conta: as partes da seção "O começo em partes", 22 ms de leitura
do módulo, 50 ms de compilação e 2 ms de instância, vêm de uma só rodada
de antes do passo 28. O que falta é o começo do deno, a execução do
código e o coletor.

##### A medida que fica no repositório

A conta do Liftoff e as marcas de tempo da seção "O começo em partes" e
do passo 28 vieram de scripts que não ficaram, e o passo seguinte vai
querer as mesmas contas para conferir a mudança que fizer. Por isso as
duas passam a ser do `measure_pygmentize` do `measure.rs`.

O Liftoff: o teste roda o `-S default` uma vez mais no deno, fora do
`shortest`, que joga a saída fora, com o comando do `commands` do
`pygments.rs` e `DENO_V8_FLAGS=--trace-wasm-compilation-times` no
ambiente. Um `--v8-flags` não serve ali: o `deno_command_of` já pôs o
`wasi.ts` e o módulo no comando, e o que vem depois vai para o programa.
O V8 escreve na saída padrão uma linha por compilação, antes e entre as
linhas do programa:

```text
Compiled function 0x7fb7a4000bb8#809 using Liftoff, took 17290 μs and 9648920 bytes; bodysize 322810 codesize 2364600
Compiled function 0x7fb7a4000bb8#13053 using TurboFan, took 1030 μs and 225760 / 688016 max/total bytes; bodysize 205 codesize 2940 name wasm-function#13053
```

O `#809` conta as funções importadas, e o corpo dele é o 803º da seção
de código, o do `_static.py`. Uma função que sobe de nível tem uma linha
de cada. O teste acha `Compiled function` em qualquer ponto da linha e
lê dela o índice, o compilador, o `took` e o `bodysize`. Ele falha com
uma mensagem quando uma dessas linhas não se lê, quando não há nenhuma
do Liftoff, quando o deno sai com código diferente de zero, quando um
índice cai nas importações ou depois do último corpo, e quando uma
linha do trace cai no meio de uma linha do programa: um deno que mudou o
formato não pode dar uma soma errada em silêncio. O V8 escreve cada
linha do trace num `write` próprio, e a saída do deno vai para um
arquivo, onde cada `write` fica inteiro; num pipe que enche, um `write`
de mais de `PIPE_BUF` bytes, como os 6 KB que o `pygmentize` escreve de
uma vez, pode ser cortado por uma linha do trace. A saída do programa
com os mesmos argumentos já foi comparada com a do CPython, pelo
`difference`, no começo do `measure_pygmentize`. O número de
funções importadas vem da seção de importações do módulo, e o de corpos
da seção de código, lidas pelo `wasmparser`; nada disso fica fixo no
teste.

O teste escreve a versão do deno e do V8, porque o V8 diz que o trace é
"developer-only"; quantas funções o Liftoff compilou, de quantos corpos;
a soma do `took` do Liftoff, que roda na thread principal na primeira
chamada de cada função e por isso entra no tempo do começo; a soma do
TurboFan, dita como trabalho de fundo, que não entra inteira no tempo do
começo; e as dez funções de maior `took` do Liftoff, com o índice, o
`took`, o `bodysize` e o número de locais do corpo. A conta dos locais de
um corpo, pelo `get_locals_reader` do `wasmparser`, sai do
`declared_locals` do `tests/run/main.rs` para uma função sobre um
`FunctionBody`, que os dois usam, num commit de refactor antes.

As marcas: o próprio `wasi.ts` escreve na saída de erro o tempo da
leitura do módulo, do `WebAssembly.compile`, da instância, e do `_start`
até a primeira escrita e até o fim, quando a variável de ambiente
`WASI_TIMES` não é vazia. O `deno_command_of` e o teste unitário que
roda o `wasi.ts` ganham o `--allow-env=WASI_TIMES`, que só deixa o
script ler essa variável; sem a variável, o `wasi.ts` faz o que faz
hoje, e sem a permissão ele falha. Uma cópia do `wasi.ts` com as
marcas, como a das seções acima, teria de seguir o original a cada
mudança, e o usuário escolheu a variável. O teste roda o `-S default`
dez vezes com ela, lê as marcas da saída de erro, falha se faltar
alguma, e escreve a mediana de cada marca. Roda também dez vezes com
`DENO_V8_FLAGS=--no-wasm-lazy-compilation`, que compila todos os corpos
antes do `_start`, em várias threads: aí o `WebAssembly.compile` é a
compilação inteira, e o `_start` até o fim é a execução dos corpos dos
módulos e o coletor, sem compilação.

O módulo não tem a seção de nomes, então a lista dá índices. O módulo
Python de cada uma das dez, e o índice da função que cria os literais
`str`, vêm de ler o módulo pelo `wasm-tools print`, à mão, e vão para o
registro, não para o teste. Uma seção de nomes no módulo é uma mudança
do compilador, com custo em bytes, e fica fora deste passo.

##### As medidas à mão

Na mesma máquina de 36 núcleos das seções acima, sem outra carga, com o
módulo do `measure_pygmentize` no commit do teste, o deno 2.9.8 e o
CPython 3.14.10, e a mediana de dez rodadas do `hyperfine` onde há tempo
total. As linhas de comando vão para o registro, para que outra sessão
as repita.

- O `measure_pygmentize` inteiro, com o Liftoff e as marcas acima.
- O começo do deno sozinho, com um script vazio, e o `-S default` pelos
  comandos do `commands`, para ter a mesma base do passo 28.
- O `-S default` com `--no-wasm-lazy-compilation` e com
  `--liftoff-only`, pelo `DENO_V8_FLAGS`. O segundo tira o TurboFan, e a
  diferença dele para o padrão é o que o TurboFan custa ao relógio. As
  flags não valem no navegador, mas mostram quanto do começo é a
  compilação e quanto é a ordem dela.
- O padrão e o `--no-wasm-lazy-compilation` de novo sob `taskset -c
  0-3`, porque a compilação em várias threads esconde em 36 núcleos o que
  uma máquina de quatro paga.
- A soma das pausas do `--trace-gc` numa rodada do `-S default`.
- O `--prof` do deno, lido pelo `node --prof-process`, rodado no
  scratchpad, porque ele escreve o `isolate-*-v8.log` no diretório atual.
  Ele divide os ticks entre o código do módulo (`wasm-function[N]`, nos
  índices do trace), o coletor e o binário do deno. O deno vem sem
  símbolos, e o perfil não separa o Liftoff do resto do deno; o perfil de
  baixo para cima diz sob que função do módulo caíram os ticks do deno.
  O `node` avisa que a versão do V8 que escreveu o log é outra, e a
  divisão vale só como ordem de grandeza.
- No CPython, o `-X importtime` do mesmo comando, pelo
  `PYTHONPROFILEIMPORTTIME=1`, que escreve na saída de erro, para dar o
  tempo total dos corpos dos módulos do lado dele.

##### O registro

Os números vão para uma seção "O começo depois do passo 28", depois
desta. Ela tem uma tabela das partes do `-S default` nos dois lados, em
que cada linha diz de que rodada e de que meio vem, e que termina com
uma linha "sem conta": a mediana do `hyperfine` menos a soma das partes.
Depois vêm as dez funções do Liftoff com o módulo Python de cada uma, e
a função que cria os literais `str`, com o `took` e os ticks do `--prof`.
A seção termina com a maior parte que sobra e com as mudanças que a
atacariam, cada uma com o ganho que a medida permite inferir, dito como
inferido. Entre elas podem estar mudanças fora do compilador, como o
cache do código compilado no deno ou a compilação em fluxo na página,
marcadas como tais. A escolha entre elas volta ao usuário.

##### Os commits

1. `compiler: count the locals of one body in the test helpers`
2. `compiler: time the parts of the start in wasi.ts`
3. `compiler: measure the Liftoff and the start of pygmentize`
4. `plans: record the parts of the start after step 28`

#### O começo depois do passo 28

Medido em 12/dez, com o porte em `e3d43241` e o compilador em
`9f725999`, cujo módulo é o mesmo do passo 28, com 16881615 bytes. A
máquina das seções acima estava com carga, então tudo rodou noutra de 36
núcleos, sem outra carga, com outro processador da mesma família: os
números não se comparam um a um com os de antes, e a base foi medida de
novo nela. O deno é o 2.9.8, com o V8 15.0.245.2, e o CPython é o
3.14.10. O `measure_pygmentize` rodou pelo binário do teste, compilado
aqui no `--release`, com `DENO` apontando para o deno. As medidas à mão
usaram os comandos do `commands`, com o `--allow-env=WASI_TIMES` do
`deno_command_of`:

```sh
OURS="$DENO run --quiet --allow-read --allow-env=WASI_TIMES compiler/tests/wasi.ts $WASM $SCRIPT -S default -f latex"
THEIRS="env PYTHONHASHSEED=0 PYTHONIOENCODING=utf-8:strict python3.14 -B $SCRIPT -S default -f latex"
hyperfine -N --runs 10 --warmup 1 --input /dev/null \
  "$DENO run --quiet empty.ts" "$OURS" "$THEIRS" \
  "env DENO_V8_FLAGS=--no-wasm-lazy-compilation $OURS" \
  "env DENO_V8_FLAGS=--liftoff-only $OURS" \
  "taskset -c 0-3 $OURS" "taskset -c 0-3 $THEIRS" \
  "env DENO_V8_FLAGS=--no-wasm-lazy-compilation taskset -c 0-3 $OURS"
DENO_V8_FLAGS=--trace-gc $OURS </dev/null
DENO_V8_FLAGS=--prof $OURS </dev/null >/dev/null; node --prof-process isolate*.log
PYTHONPROFILEIMPORTTIME=1 $THEIRS </dev/null
```

As medianas do `hyperfine`, em ms:

| Rodada | 36 núcleos | 4 núcleos |
|---|---|---|
| deno com um script vazio | 23 | |
| `-S default` | 643 | 709 |
| `-S default`, `--no-wasm-lazy-compilation` | 502 | 523 |
| `-S default`, `--liftoff-only` | 670 | |
| CPython | 226 | 228 |

As partes do `-S default`, no padrão do V8:

| Parte | ms | De onde |
|---|---|---|
| O deno até o `wasi.ts` | 23 | o script vazio |
| O `wasi.ts` até ler o módulo | 24 | marcas, mediana de 10 |
| O `WebAssembly.compile` | 57 | marcas, mediana de 10 |
| A instância | 2 | marcas, mediana de 10 |
| O `_start` até a primeira escrita | 520 | marcas, mediana de 10 |
| dela, o Liftoff | 377 | trace, uma rodada |
| dela, as pausas do coletor | 28 | `--trace-gc`, 8 pausas, uma rodada |
| dela, o resto: a execução | 115 | a diferença |
| A primeira escrita até o fim | 0 | marcas, mediana de 10 |
| Sem conta | 17 | 643 menos a soma acima |

Com o `--no-wasm-lazy-compilation`, as marcas dão 317 ms ao
`WebAssembly.compile`, que compila os 13078 corpos pelo Liftoff em várias
threads, e 104 ms do `_start` até a primeira escrita: a execução e o
coletor, sem compilação. Os 104 ms confirmam a ordem dos 115 + 28 ms da
tabela, que vêm de rodadas diferentes. O `--prof` dá 78% dos ticks ao
binário do deno, onde estão o Liftoff e a compilação, 9% ao código do
módulo, 6% ao coletor e 13% a outro C++. No CPython, a soma do `self` do
`-X importtime` dá 229 ms em 381 módulos, mais que a rodada inteira sem
ele, de 226 ms: o CPython gasta quase todo o começo importando, e o
`importtime` pesa no que mede.

O Liftoff compilou 2561 dos 13078 corpos, e o TurboFan levou 195 ms em
threads de fundo. O `--liftoff-only` deixa o começo 27 ms mais lento, e o
TurboFan ajuda. As dez funções de maior Liftoff somam 56 ms dos 377: o
custo se espalha pelas 2561. O nome de cada uma vem dos literais `str`
que ela lê, achados à mão pelo `wasm-tools print` e pelos segmentos de
dados; o módulo Python vem de procurar esses literais no porte:

| Função | Liftoff | Corpo | Locais | O que é |
|---|---|---|---|---|
| `#809` | 21,0 ms | 322810 bytes | 7 | o corpo de `lexers/_static.py` |
| `#1867` | 4,7 ms | 33882 | 436 | a `HaxeLexer`, de `lexers/haxe.py` |
| `#1102` | 4,7 ms | 95451 | 4 | o corpo de `lexers/_lilypond_builtins.py` |
| `#1942` | 4,2 ms | 29881 | 433 | a `Tads3Lexer`, de `lexers/int_fiction.py` |
| `#4130` | 4,0 ms | 64689 | 2 | um despacho pelo id da classe, com uns mil braços, que só a `#4122` chama |
| `#2156` | 3,9 ms | 30885 | 379 | a `WikitextLexer`, de `lexers/markup.py` |
| `#1107` | 3,9 ms | 78468 | 4 | o corpo de `lexers/_cocoa_builtins.py` |
| `#2834` | 3,7 ms | 28929 | 346 | a `XQueryLexer`, de `lexers/webmisc.py` |
| `#2060` | 2,9 ms | 52656 | 91 | a `RacketLexer`, de `lexers/lisp.py` |
| `#1105` | 2,9 ms | 57289 | 4 | o corpo de `lexers/_scilab_builtins.py` |

A função que cria os 87334 literais `str` é a `#13053`, com 205 bytes de
corpo: o Liftoff a compila em 30 μs, e o TurboFan, no fundo, em 3,2 ms,
porque o laço dela roda muito. O `--prof` dá 14 ticks a ela, uns 2,6%
da rodada, perto de 17 ms.

##### A maior parte

O Liftoff na thread principal é a maior parte: 377 ms dos 643, uns 59%.
A execução fica em uns 104 a 115 ms, metade do CPython inteiro, e o
coletor em 28 ms. O resto é o deno, a leitura e a compilação do módulo,
uns 106 ms. O Liftoff se espalha pelo código que roda uma vez no começo:
os corpos dos módulos e das classes dos lexers, que o `_static.py`
importa todos. Cada um é compilado pelo Liftoff, roda uma vez, e não
roda mais.

As mudanças que a atacariam, com o ganho inferido das medidas acima, sem
medida própria:

1. Compilar o módulo antes do `_start`, em várias threads, como o
   `--no-wasm-lazy-compilation` faz: 643 para 502 ms em 36 núcleos e 709
   para 523 em quatro. A flag não vale no navegador. Fora do compilador,
   no `wasi.ts` e na página, falta ver se o V8 aceita pedir a compilação
   inteira sem flag, como pelas dicas de compilação do módulo, que este
   passo não conferiu.
2. Emitir menos código que roda uma vez: o corpo de um módulo e de uma
   classe com menos instruções por linha do Python, como um `try` a
   menos por `import` ou os atributos de uma classe montados de uma
   tabela. O ganho cresce com o que sumir dos 377 ms; quanto some depende
   da forma, que precisa de um passo de desenho.
3. Carregar os lexers só quando usados, o que o porte faria sem mudar o
   compilador: o `-S default` não precisa de nenhum. O CPython também
   carrega todos hoje, e o ganho seria dos dois lados; perto de todo o
   Liftoff dos lexers sairia do deno, mas o porte deixaria de seguir o
   `pygmentize.py` como ele é.
4. O cache do código compilado, fora do compilador: o deno compila de
   novo a cada processo, e o navegador guarda o código só com a
   compilação em fluxo. O que o V8 guarda do Liftoff não foi conferido.

A escolha entre elas voltou ao usuário, que decidiu em 13/dez não fazer
nenhuma delas. Antes, o começo foi medido também no Node, numa máquina
de 28 núcleos sem carga, por uma tradução do `wasi.ts`, com a mesma
saída. As medianas de 10 rodadas, em ms, menos o script vazio de cada
um: o deno 2.9.8, com o V8 15.0, dá 614, e 456 com o
`--no-wasm-lazy-compilation`; o Node 24.22.3, com o V8 13.6, dá 653 e
511; o Node 26.14.0, com o V8 14.6, dá 636 e 499. O CPython dá 222. O
quadro é o do deno: o Liftoff compila os mesmos 2561 corpos, que somam
450 ms no trace do Node 26.

#### No porte

- Os `__init__.py` de `styles`, `formatters` e `lexers` deixam de importar
  o que não é portado. A busca dinâmica de cada um, com o
  `get_lexer_by_name`, vai para um módulo `_dynamic` ao lado, que só o
  CPython usa, e o `cmdline.py` e os testes mudam os imports. O `pytest`
  continua verde.
- `Include`, `Default` e `_Inherit` ganham o `@final`.
- O `Cs` de `unistring.py` sai.
- A classe dentro de função de `python.py` vira duas classes do módulo.
- O `_state` de `robotframework.py` ganha a anotação `Callable[[str,
  int], None]`.
- Um script novo na raiz chama o `main` do `pygmentize` com `sys.argv` e
  a entrada, e escreve o resultado. Ele vem com o commit 24, no passo 24.

#### Os commits

1. `compiler: leave the annotations unevaluated, as CPython 3.14`
2. O porte, com tudo da seção acima menos o script.
3. `compiler: return None at the end of a function that may give None`
4. `compiler: refuse a function of a class read through an object`
5. `compiler: read the names of a class in its body`
6. `compiler: read a staticmethod in the body of its class`
7. `compiler: join the types of a class attribute assigned twice`
8. `compiler: run statements in the body of a class`
9. `compiler: accept a class attribute that may lose its value`, com o
   `del`.
10. `compiler: accept a generator expression in the body of a class`
11. `compiler: suggest a name in a function with a parameter self`
12. `compiler: suggest a name for an attribute without a value`
13. `compiler: order two uniform tuples without a pair of classes`
14. `compiler: keep a long tuple as a tuple of any length`
15. `compiler: test a value with isinstance(x, tuple)`
16. `compiler: read an item of a union of tuples`
17. `compiler: accept a module name that hides a builtin`
18. Os itens pequenos, um commit para cada um.
19. `compiler: create the str literals in a loop`
20. `compiler: build the text of a traceback from its parts`
21. `compiler: compile a pattern of re in the prelude`, depois de
    `compiler: give a module of the prelude its globals`, dos quatro
    commits dos inteiros de máquina e dos três commits dos problemas que
    o protótipo achou. Ele traz a declaração do `I32`.
22. `compiler: translate the regex engine of CPython to the prelude`,
    com o resto da declaração do `I32`.
23. `all: accept import re with the wasmgc backend`, com a compilação
    do `I32`.
24. `all: accept sys.argv and the standard streams with wasmgc`
25. As recusas da medida do passo 19, um commit para cada uma.
26. `compiler: compare pygmentize with CPython`, um teste ignorado por
    padrão, que roda os exemplos de `tests/examplefiles` no deno pelo
    script do porte, que o commit 24 já fez.
27. `docs`, com as medidas.

Os commits 13, 14, 19 e 20 medem o módulo com todos os lexers, e o 19
mede também o tempo do `_start` no V8. A estimativa é de 18 a 19 MB antes
do `re`, e o alvo é ficar abaixo de 20. O outro alvo é um `pygmentize` mais
rápido que o do CPython, com o tempo de começar incluído. Esse alvo pode
pedir que os lexers carreguem só quando são usados, e a medida do 19
decide.

#### O que fica de fora

A classe dentro de função, as classes genéricas, o `match`, os
surrogates, o `latexminted` e o `wasm-opt`, que só leva os 35,3 MB a 30 e
custa 5 minutos de CPU.

## Testes

- Cada parte traz os testes do que compila, em `compiler/tests/run/`, com
  o CPython como oráculo do stdout, do stderr e do código de saída, no
  wasmtime e no deno.
- As sondas entram como teste no item 1, com um prefixo no nome de cada
  arquivo, porque um arquivo chamado `abc.py` esconde o módulo do
  typeshed dos outros. Quatro sondas desta análise testam outra coisa e
  são corrigidas antes: `protocol`, `exit_builtin`, `e_math_sqrt` e
  `exc_during_handling`.
- Cada divergência declarada tem um teste com uma frase que a explica. O
  teste falha se a saída passar a ser igual à do CPython, e assim a lista
  não guarda uma divergência que já acabou. O jwonder faz assim.
- Antes de comparar, o teste troca cada endereço `0x[0-9a-f]+` por um
  marcador, na saída do spython e na do CPython.
- Casos de borda com o CPython como oráculo:
  - o traceback de uma exceção capturada e lançada de novo em outra
    função com `raise e`, de uma devolvida por uma função e lançada por
    outra, de um `raise e` dentro do próprio `try`, e de um `finally` que
    roda código e relança;
  - `return` dentro de `finally`, `break` e `continue` dentro de `try` e
    de `finally`, um `return x` com `x` mudado no `finally`, e um `try`
    dentro de um `except`;
  - a exceção do aluno com `__init__` que não chama `super().__init__`,
    com argumento nomeado, e o `str` e o `repr` de `KeyError` e de
    exceções com zero, um e dois argumentos;
  - o nome do `as` lido depois do `except`, no módulo e na função;
  - um `IndexError` do runtime dentro de um `except`, e um `raise`
    sozinho numa função chamada pelo `except`;
  - um `RecursionError` capturado e a recursão de novo;
  - um `__repr__` que lança dentro de um `print` de lista, capturado;
  - `exit()`, `exit(256)`, `exit(-1)` e `exit("msg")`;
  - o desempacotamento com itens de menos e de mais, de um iterador do
    aluno, e com `*` no meio;
  - a ordem e o `hash` de tuplas como chaves de `set`, na ordem do
    CPython;
  - `xs[5] += f()` com o índice fora, que não chama `f`, e as marcas sob
    o subscrito;
  - `[[0] * 2] * 2` com a mudança de uma linha, `[0] * -3`, `a += a` e
    `a[1:3] = a`;
  - `map` com uma função que lança `StopIteration`, e `zip` com o primeiro
    argumento menor;
  - um `for` sobre um iterador do aluno que termina, seguido de uma
    exceção fora de qualquer `try`, cujo traceback não mostra o
    `StopIteration`;
  - a mudança de um `dict` durante a iteração por uma view;
  - os empates do formato de `float`, como `f"{0.125:.2f}"`, o
    agrupamento com `,` e `_`, `format(5, "<05")`, `f"{True:>5}"` e
    `f"{x=}"` com espaços;
  - um `match` com padrão de classe de uma subclasse, uma guarda que
    falha depois de ligar um nome, `case 1` com `True` e uma sequência
    dentro de uma classe;
  - um `classmethod` chamado por uma instância de subclasse, e um
    atributo de classe redefinido na subclasse e lido num método da base;
  - um Enum com apelido, o `print` da classe e um `set` de membros.

## Riscos

- **O desenrolar das exceções.** Um `finally` com saídas encaixadas, um
  `return` dentro de um `finally` e uma exceção dentro de um `except`
  mexem com o local da saída, o global da exceção tratada, a marca do
  quadro, a pilha do `repr` e o contador de profundidade ao mesmo tempo.
  Um erro aí aparece só no traceback.
- **A abstração de despacho.** Ela muda o despacho que a fatia 6
  construiu no `resolve_slots`, de que o `print`, o `==`, o `hash` e as
  cópias do prelude dependem. Ela vem antes de qualquer construção nova
  da 7f, só com a cadeia, e com o portão dos testes da fatia 6.
- **O tamanho do módulo.** Cada forma de tupla, cada tabela do
  `Implements`, cada adaptadora e as 25 classes de exceção do runtime geram
  código. A sondagem S2 mede a tupla.
- **A troca do `$Exc`.** O runtime, os doctests e o traceback leem o
  `$Exc` de hoje. A etapa 46 troca isso sem sintaxe nova, com o portão
  dos tracebacks iguais.
- **O `ty`.** Os limites da seção "Os limites do checker" podem ter
  parentes que as sondas não acharam, e cada um pede uma mudança no fork.

## Geradores, para o fim

O plano do item está na seção "As funções com `yield`", que substitui o
desenho desta. Esta fica como registro da primeira análise.

O usuário deixou a função com `yield` para o fim do plano do backend, em
13/nov/2026. A fatia 7 não a compila, e a parte 7k dá o diagnóstico. A
expressão geradora que um consumidor recebe na hora, como `sum(x for x
in xs)`, continua como hoje. As duas notas da fatia 6 vão junto: a
tabela `substitutes` sai quando o `<genexpr>` receber o iterador, e
`sum`, `min` e `max` passam a consumir o iterador sem lista. Esta seção
guarda o desenho e o que a análise achou, para quando a parte vier.

A parte compila a função com `yield`, com `yield` como comando e como
valor de uma atribuição, `yield from`, o `return` com valor, a expressão
geradora como valor e a regra da PEP 479, em que um `StopIteration` que
escapa do corpo vira `RuntimeError: generator raised StopIteration`,
que o item 49 já traz para a expressão geradora que um consumidor recebe
na hora. O
checker aceita `yield from` como comando, que descarta o valor. O `ty`
dá `Unknown` ao valor de `yield from` sobre uma lista ou outro gerador, e
ao `yield` de um gerador anotado com `-> Iterable[int]`, e o fork precisa
disso corrigido antes de usar esses valores.

Uma função com `yield` vira uma classe gerada, com o número do estado e
o último item. O corpo usa os locais do wasm, como uma função comum, e a
cada `yield` guarda todos eles no objeto e os lê de volta na retomada.
Isso vale também para as flags de definição, as células e o ambiente da
closure, que hoje são locais do emissor. A lista dos locais que o
gerador guarda sai do emissor, que é quem cria esses locais, e não de
uma análise anterior que tente adivinhá-los. Uma análise assim causou
vários crashes no backend do Gleam. Um local morto também fica guardado,
e o objeto que ele aponta continua vivo até o gerador acabar. Uma
variável que o item 22 espalha vira vários locais, e o gerador guarda
cada um.

A lowering transforma só os comandos que têm um `yield` dentro. O corpo
vira um laço com um `br_table` sobre o estado, e cada `yield` guarda o
estado seguinte e sai. Um comando sem `yield` dentro continua
estruturado. É a transformação do regenerator do JavaScript, sobre a IR
em árvore. O `ForRange` guarda o contador em temporários do emissor, e
num gerador ele vira um `While` sobre variáveis da IR. O `yield` só é
aceito como comando e como valor de uma atribuição, porque um `yield` no
meio de um operando deixaria valores na pilha do wasm.

Um gerador terminado, ou que lançou, dá `StopIteration()` a cada `next`.
Depois de `return v`, o primeiro `next` dá `StopIteration(v)`, e o
seguinte dá `StopIteration()`. Um gerador que chama `next` sobre si mesmo
lança `ValueError: generator already executing`. O traceback mostra o
quadro do gerador quando ele lança, e cada retomada conta no contador de
profundidade.

A expressão geradora passa a ser um gerador como os outros. A função
`<genexpr>` recebe o iterador do primeiro iterável, como no CPython, e a
tabela `substitutes` sai. Hoje um nome de uma compreensão em volta vai
para o `<genexpr>` como cópia, o que só vale porque o consumidor roda na
hora. Como valor, o gerador captura o nome como uma closure captura.

O gerador salva o global da exceção tratada a cada `yield` e o restaura a
cada retomada. Cada gerador ganha o seu `$Class` e o seu bit na tabela
de `Iterator`, e o `print` de um gerador escreve o endereço sintético
como os outros objetos.

O CPython lança um `GeneratorExit` no `yield` parado quando libera um
gerador abandonado, pela contagem de referências, e o WasmGC não avisa
quando um objeto deixa de ser usado. O código que roda nessa hora fica de
fora, com um diagnóstico:

- o `yield` dentro de um `try` com `finally`;
- o `yield` dentro de um `try` cujo `except` captura o `GeneratorExit`,
  que são o `except:` sem classe, `except BaseException` e `except
  GeneratorExit`;
- o `yield` dentro de um `with`.

Com `for n in g(): break`, um gerador com `try: yield 1` e `except:
print("capturou")` escreve `capturou` no CPython. Um `yield` num `try`
que só tem `except Exception`, ou classes abaixo dela, não tem o
problema. `send`, `throw` e `close` são a outra metade dessa decisão, e o
usuário a toma quando a parte vier.

Uma sondagem mede o tempo de um gerador de 10^6 itens no V8, contra o
CPython e contra a mesma conta numa lista, com o laço numa função chamada
várias vezes. Os casos de borda com o CPython como oráculo:

- um gerador que lança no meio, um gerador terminado, um gerador
  infinito com `zip`, um `StopIteration` dentro de um gerador, um gerador
  que faz `yield` dentro de um `except`, e `yield` dentro de um laço
  dentro de um `if`;
- o desempacotamento de um gerador.

O risco da parte é a máquina de estados. Um estado errado retoma no lugar
errado sem nenhum erro do wasm.

## Decisões

O usuário decidiu os onze pontos em 13/nov/2026, com o critério de
escolher o desenho mais robusto a longo prazo, e não o que basta a um
programa pequeno.

1. A ordem das partes é a da seção "O que a fatia entrega", revista em
   27/nov/2026, e os inteiros grandes são a fatia 8, logo depois desta.
2. As exceções são classes do prelude em Python, com o descritor
   `$Class`.
3. A iteração usa o `next() -> bool` interno, e o `StopIteration` só
   aparece no `__next__` público, no adaptador do iterador do aluno e no
   `next()` de `map` e de `filter`.
4. A função com `yield` fica para o fim do plano do backend.
5. A herança em que só uma base tem campos entra. O despacho fica atrás
   de uma abstração na IR, com o mecanismo num módulo do emissor: a
   cadeia de `ref.test` para poucos corpos e o id de classe, com
   `br_table` e intervalo, para muitos. A vtable perdeu nas medidas do
   V8 e fica como alternativa.
6. O módulo `abc`, com `ABC` e `abstractmethod`, entra, no item 41. O
   `from __future__ import annotations` saiu em 8/dez.
7. A classe como valor geral entra, com `type[C]`, no item 37.
8. O `%` de `str` entra, no item 20.
9. O `with` entra, no item 48, e o `contextlib` vai com os geradores.
10. `NamedTuple`, `TypedDict`, `Flag`, `IntFlag`, `frozenset`, `Sequence`
    e `Mapping` entram, nos itens 18, 23, 24 e 36.
11. O `print` escreve um endereço sintético, tirado do campo de
    identidade, que só existe nas classes que o pedem e é preenchido no
    primeiro uso.

Em 14/nov/2026, depois da medida da seção "A lista como classe do
prelude", o usuário decidiu que a lista vira a classe `List[T]` do
prelude, antes da parte de lista do item 6.

Em 20/nov/2026, depois das medidas da seção "O item 22", o usuário
decidiu que o `next()` interno devolve `tuple[bool, T]`, como o
`Option<T>` do Rust, no lugar do `next() -> bool` da decisão 3, e que a
tupla volta por valor. O `StopIteration` continua só nos mesmos lugares.

Em 21/nov/2026, o usuário decidiu que um valor de `Iterable[T]`, de
`Sequence[T]` ou de `Mapping[K, V]` guarda o próprio objeto, e que o
braço da chamada converte o item, como diz a seção "O item 24". A
representação do `int` e do `bool` fica para a fatia 8, com uma medida.
O [plano do modelo de objeto](010-object-model.md) revogou esse
ponto e copia os genéricos por representação.

Em 22/nov/2026, na revisão do item 24, o usuário decidiu que não há
conversão implícita de `bool` para `int` nem de `int` para `float` em
nenhum lugar, e o item 24a entra antes do item 25. O `strict_numbers` do
fork recusava só a anotação e o parâmetro declarado, como `f(True)` com
`x: int` e `x: float = 1`, e o checker ainda aceitava `True + 1`, `1 <
True`, `[1, 2][True]`, `[0] * True`, `range(True)`, `abs(True)`,
`sum([True])`, `math.sqrt(True)`, `1.5 + 1`, `math.sqrt(4)`, `max(1.5,
2)` e `sum([0.5], 1)`. Ficam as conversões explícitas, `int(True)` e
`float(1)`, e as operações de `int` que devolvem `float`, como `1 / 2` e
`2 ** -1`. A igualdade e a busca entre tipos, como `1 == 1.0`, `True in
{1: 'a'}` e `{1: 'a'}.get(True)`, não convertem um operando e esperam a
decisão do item.

Revogado pelo [plano do modelo de objeto](010-object-model.md),
que leva essas regras para os lints dos níveis.

## O que a revisão mudou

Três revisores leram a primeira versão, um técnico, um da semântica do
CPython 3.13 e um do escopo.

- As classes que o runtime lança passaram a ser sempre instanciadas, e o
  traceback passou a usar uma função do prelude para a última linha.
- O quadro da função que captura entra na captura, com a marca que evita
  o quadro dobrado no `raise` sozinho.
- O `leave` do `return` foi para depois do `finally`, e o `try` guarda a
  pilha do `repr`. O local do contador saiu, porque o `reraise` já o
  restaura.
- A cadeia dos tipos estruturais deixou de vir das coerções e passou a
  cobrir todo tipo que satisfaz o protocolo.
- O `cls` e o atributo de classe passaram a despachar pela classe exata,
  e o atributo comum com valor no corpo entrou como default do campo.
- O descritor `$Class` foi para a parte das classes, que o usa antes das
  exceções.
- A tupla virou uma classe gerada.
- O gerador guarda os locais a cada `yield`, em vez de os mover para
  campos, e o `yield` dentro de `finally` e de `with` saiu, porque o
  CPython roda esse código quando libera o gerador.
- O `%` ganhou leitor próprio, e o `str.format` ficou com o modelo
  literal.
- A iteração do prelude veio para antes das exceções, porque o nível 3 a
  usa, e os limites do `ty` vieram para antes dela.
- O `__name__` veio da fase do REPL para a parte dos módulos.
- As exceções ganharam quatro etapas, o formato ganhou parte própria, e
  os inteiros grandes viraram a fatia 8.
- A tabela de níveis foi corrigida, e entraram a variável de dois tipos,
  o `str` de uma união, `class C()`, os métodos especiais numa dataclass,
  `<<` e `>>`, os nomes de `typing` que faltavam, a classe local e as
  opções de `dataclasses` e `enum`.
- A primeira versão dizia que o checker já recusava a maioria do que fica
  de fora. Ele aceita boa parte, e a 7k cobre isso.
- Os casos de borda ganharam as regras do CPython que os revisores
  conferiram no `python3.13`.

## O que a comparação mudou

O jwonder, que compila Java para WasmGC, e o backend wasm do Gleam
resolvem parte destes problemas. A comparação com os dois mudou o plano
assim.

- O `except` passou a ser o `IsInstance`, sem subir pelas bases, e a tag
  continua uma só.
- A lista das classes que o runtime lança passou a sair da tabela do
  emissor.
- O `$Class` virou um global imutável, com o `ref.eq` para `type(x) is
  C`.
- O despacho passou para trás de uma abstração, com o id de classe para
  muitos corpos e a cadeia para poucos. A decisão 5 chegou a propor a
  vtable e a tabela em baldes do jwonder, e a medida do V8 no plano da
  fatia 6 a derrubou.
- A chave da tupla gerada é a lista de `Rep`.
- O corpo de um `case` com `|` sai uma vez.
- A S1 mede só no V8, o laço medido fica fora do corpo do módulo, e a S4
  parte da medida do sgleam.
- Cada divergência declarada ganhou um teste nos dois sentidos.

Ficaram de fora o traceback sem quadros do jwonder, as itables dele, que
servem aos arrays covariantes do Java, e o dict, a string e as chamadas
de cauda do Gleam, que não seguem a semântica do Python.

## O que muda no plano do backend

A lista das fatias passa a ter a fatia 7 como a linguagem completa, com
este plano, e a fatia 8 como os inteiros grandes. As imagens, os
programas interativos, o `input`, o `...` como comando e o capítulo 09
vão para a fatia 10, com o REPL, e o item "As imagens" de "Em aberto"
vai junto. Os geradores viram a fatia 11.
