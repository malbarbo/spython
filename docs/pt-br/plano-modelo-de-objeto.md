# Plano: o modelo de objeto do Python, com especialização pelos tipos

Este plano muda a base do [backend WasmGC](plano-backend-wasmgc.md). O
usuário o decidiu em 22/nov/2026, no meio do item 24a da [fatia
7](plano-fatia-7-linguagem.md), e ele vale antes do resto da fatia.

## Por que mudar

O backend nasceu especializado. Cada valor tinha a representação do seu
tipo exato, e o objeto genérico entrou depois, como exceção. Um tipo que
o backend não sabia representar, como `list[int | float]`, tinha que ser
recusado pelo checker. O item 24a mostrou o custo disso. A regra "uma
variável de tipo não junta tipos sem relação" teve que ser fechada nos
argumentos, nas literais, nas literais aninhadas, nos operadores, nos
stubs e nos retornos, e cada caminho fechado abria outro. O ty foi
desenhado em torno de uniões, e a regra brigava com ele em cada caminho
de inferência.

A mudança inverte a ordem. Todo valor é um objeto, com a semântica do
Python, e o compilador especializa onde o tipo é exato. O checker deixa
de proteger o compilador e só recusa o que é erro ou escolha da
linguagem.

## A linguagem

O checker continua rígido. Um programa só roda se os tipos conferem, sem
`Any` e sem `Unknown`, e sem as saídas que o ty deixa abertas. O engine
recusa `cast`, `@no_type_check`, `TYPE_CHECKING` e todo comentário
`# type: ignore` ou `# ty: ignore`, inclusive o do topo do arquivo. Para
os comentários, ele desliga `respect-type-ignore-comments` no ty, e um
lint novo recusa os três primeiros. Toda função tem assinatura, e todo
campo de classe tem tipo. Uma classe não ganha campos novos em tempo de execução.

O que o ty resolve para uma união tem que funcionar em tempo de
execução. `[1, "a"]` é uma `list[int | str]`, e `pair(1, "a")`, com
`def pair(a: T, b: T)`, dá `list[int | str]`. A regra da junção sai.

Três regras numéricas ficam, como escolha da linguagem. Um `bool` não
entra em aritmética. Um `int` não vira `float` sem `float()`, nem num
operador nem num parâmetro. `int ** float` é recusado. São checagens
locais, que não brigam com o ty. Uma `list[int | float]` só aparece
quando o aluno a anota, e `xs[0] + 1.0` continua recusado sobre ela.

O checker não pega todo erro de tipo. O que ele deixa passar lança o
`TypeError` do CPython, com a mesma mensagem, como a ordem entre tipos
sem relação em `sorted([1, "a"])`, uma chave sem hash, um formato sem
`__format__` e `NotImplemented` dos dois lados de um operador. Os outros
erros de tempo de execução também são os do Python, como
`ZeroDivisionError`, `IndexError` e `KeyError`.

### Classes

A herança é simples. Uma classe do aluno não herda de uma classe dos
builtins, exceto `Exception` e as suas subclasses. `Enum` e `@dataclass`
continuam. Uma classe com dois pais é recusada com uma mensagem própria,
e a herança múltipla pode entrar depois, com o MRO completo.

Uma classe do aluno pode definir estes métodos especiais:

- os aritméticos (`__add__`, `__sub__`, `__mul__`, `__truediv__`,
  `__floordiv__`, `__mod__`, `__pow__`, `__neg__`, `__pos__` e
  `__abs__`), com as versões refletidas e as in-place, pelo protocolo do
  `NotImplemented`;
- os de comparação (`__eq__`, `__ne__`, `__lt__`, `__le__`, `__gt__` e
  `__ge__`), com a reflexão do Python, e `__hash__` pela regra do Python,
  em que uma classe que define `__eq__` sem `__hash__` não tem hash;
- os de conversão (`__bool__`, `__str__`, `__repr__`, `__format__`,
  `__int__`, `__float__` e `__index__`);
- os de contêiner (`__len__`, `__iter__`, `__next__`, `__contains__`,
  `__getitem__`, `__setitem__`, `__delitem__` e `__reversed__`);
- `__call__`.

`@property` entra. Ficam de fora `__getattr__`, `__setattr__`,
`__getattribute__` e `__delattr__`, os outros descritores, `__new__`, as
metaclasses, `__init_subclass__`, `__class_getitem__` e `__del__`. Os
operadores de bits (`__and__`, `__or__`, `__lshift__` e os outros) podem
entrar depois, pelo mesmo mecanismo.

### Funções

Uma função, um método ligado e um objeto com `__call__` são valores de
tipo `Callable`. A captura de uma closure segue o Python, por referência.
Uma lambda só aparece onde o contexto dá um tipo `Callable`, como `key=`
ou uma atribuição anotada. Sem contexto, os parâmetros dela ficariam
`Unknown`, e a regra do `Unknown` já a recusa. Uma função aninhada tem
assinatura como as outras. `nonlocal` e `global` entram.

## A representação

Uma referência a um valor qualquer é um `(ref null eq)`, que é a
representação uniforme que `compiler/src/emit/repr/uniform.rs` já tem.
Nela, `None` é nulo, um `int` é um `i31ref`, um `float` é um `$Float`, um
`bool` é um dos dois `$Bool` singleton e um `str` é o seu `$Str`.

A representação uniforme é extensível como as de `int`, `float` e `str`,
pela decisão 9 do [plano do backend](plano-backend-wasmgc.md). Ela vira
um enum `UniformRepr` em `emit/repr/uniform.rs`, escolhido por opção de
compilação, com uma variante hoje. A variante decide as caixas de
`float` e `bool`, a ordem dos testes que dão a classe de uma referência
e se os builtins têm cabeçalho, e nenhum outro arquivo conhece essas
escolhas. Na primeira variante, nulo é `None`, `i31` é `int`, e um
`ref.test` contra os tipos `final` `$Float`, `$Bool` e `$Str` dá os
builtins. As classes do aluno e as closures seguem o despacho do item
32. As caixas ficam no rec group do programa, para que nenhum outro tipo
tenha a mesma forma canônica. Um `$vt` comum, um `bool` em `i31` com
outra marca ou um `float` com cabeçalho viram outras variantes, que se
medem no V8 sem mexer na lowering.

`True` e `1` precisam de representações diferentes na referência, porque
`repr`, `type()` e `isinstance` os distinguem numa união. Por isso o
`bool` não é um `i31ref`. `x is None` é `ref.is_null`, e uma função
`-> None` não devolve valor no wasm.

Um valor de tipo exato fica direto. `int` e `bool` são `i32`, e `float` é
`f64`, nas variáveis locais, nos parâmetros e nos campos. O valor só vai
para a referência quando entra numa união, numa coleção de itens de
referência ou num `T`. Uma operação entre tipos exatos sai direta, sem
despacho.

O `int` fica em 31 bits por enquanto, e a representação fica preparada
para o inteiro de precisão arbitrária. Cada operação passa por um teste
de estouro, que é o ponto onde um bignum entraria. Hoje esse ponto lança
`OverflowError` onde o CPython lança, e para o programa nos outros casos,
como antes.

## O despacho

O mundo é fechado. O compilador vê o programa inteiro e o prelude, e
nenhuma classe ou método aparece em tempo de execução. Por isso a
lowering conhece, em cada ponto de chamada, os corpos possíveis, pelo RTA
e pela busca de métodos na hierarquia.

O mecanismo é o do item 32 da [fatia 7](plano-fatia-7-linguagem.md). A
IR diz a intenção com os nós `Dispatch`, `IsInstance`, `Implements` e
`ClassOf`, e o módulo `emit/dispatch.rs` escolhe como cada ponto vira
wasm. Com um corpo possível, a chamada é direta. Com poucos, é uma cadeia
de `ref.test` contra os tipos exatos `final`. Com muitos, é um id de
classe com um `br_table` que leva a chamadas diretas. A [fatia
6](plano-fatia-6-classes.md) mediu essas formas no V8, sem o `wasm-opt`,
que o spython não roda. A vtable perdeu em todos os casos, de 15% a 50%,
porque o V8 só põe em linha um `call_ref` num ponto quase monomórfico, e
um teste contra um tipo sem `final` custou o dobro do teste `final`.

Os operadores e os métodos especiais usam o mesmo `Dispatch`, e uma
operação binária numa união segue o protocolo do Python, com `__add__`,
`__radd__` e `NotImplemented`. Um protocol é estrutural, e o `Dispatch`
serve a ele sem que as classes tenham uma hierarquia comum, porque os
braços são as classes que o RTA encontra. `isinstance` com um protocol é
recusado, como o Python já exige com `@runtime_checkable`. Quando uma
classe implementa um método com uma assinatura compatível mas de outra
representação, como `-> int` onde o protocol diz `-> int | str`, o braço
converte o valor.

Uma tabela de seletores, com coloração em mundo fechado, fica como
mecanismo possível do `emit/dispatch.rs` para um ponto com muitos
implementadores sem relação, como um protocol ou um `T`. Ela só entra se
uma sondagem no V8 a favorecer.

## Genéricos

Uma função ou classe genérica tem uma cópia por representação, e não uma
por tipo. Todos os tipos de referência dividem uma cópia, em que `T` é um
`(ref null eq)` e as operações sobre `T` despacham pelos seletores. O
`float` tem uma cópia própria, em que `T` é `f64`. Assim, `List[float]`
guarda `f64` sem caixa, e `sum`, `max` e um laço numérico sobre uma
`list[float]` não alocam. Uma `list[int]` fica rápida na cópia de
referência, porque o `i31ref` não aloca. É o que o .NET faz com os seus
genéricos.

Um `T` com limite, como `def maior[T: Comparable](a: T, b: T)`, garante
ao checker que o método existe. O despacho continua em tempo de
execução, como um `dyn Trait` do Rust.

## Closures e funções de ordem superior

O modelo segue o backend wasm do Gleam
(`../gleam/compiler-core/src/webassembly.rs`, no branch `wasm-array`).
Cada assinatura tem um tipo de closure, que é uma struct com a referência
ao código, num rec group com o tipo da função do código. As capturas
ficam numa struct que estende a closure. Uma função local que só é
chamada não vira closure, e as capturas dela passam como parâmetros.
Uma função de topo usada como valor é uma closure singleton num global.
Um método ligado é uma closure que captura `self`. Uma variável capturada
e reatribuída vive numa célula, e uma variável capturada e nunca
reatribuída é copiada, como `compiler/src/lower/capture.rs` já decide.

Uma função de ordem superior é especializada pelo código do argumento
quando ele é conhecido no ponto da chamada, como uma lambda literal, o
nome de uma função ou um método de classe exata. Em
`sorted(xs, key=lambda p: p.idade)`, a cópia de `sorted` chama o `key`
com um `call` direto, que o `wasm-opt` pode inlinar. O valor passado
continua sendo a mesma closure. Há um limite de cópias por função, como
as 32 do Gleam.

## A ordem

O backend atual evolui em passos, e cada passo mantém verdes os testes
que comparam com o CPython.

1. No fork do ruff, o checker volta a aceitar as uniões. Ficam os commits
   de `bool`, de `int` e `float` em operadores e parâmetros, de `**` e do
   stub do `sum`. Saem as junções de variáveis de tipo, os itens de
   literal e a forma da literal. O engine fecha as saídas do checker.
2. No compilador, as uniões e os `T` usam a representação uniforme, e os
   programas como `[1, "a"]` e `list[int | str]` passam a rodar.
3. O item 32 da fatia 7 junta o despacho em `emit/dispatch.rs`, sem
   mudar a saída, e os operadores e os métodos especiais passam a
   despachar por ele.
4. Os genéricos passam a ter uma cópia por representação, no lugar da
   cópia por tipo de item.
5. As funções de ordem superior são especializadas pelo código do
   argumento.
6. As closures ganham o tipo por assinatura e o lambda lifting onde ainda
   faltarem.
