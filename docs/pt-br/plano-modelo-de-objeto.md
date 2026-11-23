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
`Any` e sem `Unknown`, e sem as saídas que o ty deixa abertas, como
`cast` e `# type: ignore`. Toda função tem assinatura, e todo campo de
classe tem tipo. Uma classe não ganha campos novos em tempo de execução.

O que o ty resolve para uma união tem que funcionar em tempo de
execução. `[1, "a"]` é uma `list[int | str]`, e `pair(1, "a")`, com
`def pair(a: T, b: T)`, dá `list[int | str]`. A regra da junção sai.

Três regras numéricas ficam, como escolha da linguagem. Um `bool` não
entra em aritmética. Um `int` não vira `float` sem `float()`, nem num
operador nem num parâmetro. `int ** float` é recusado. São checagens
locais, que não brigam com o ty. Uma `list[int | float]` só aparece
quando o aluno a anota, e `xs[0] + 1.0` continua recusado sobre ela.

Os erros de tempo de execução continuam os do Python, como
`ZeroDivisionError`, `IndexError` e `KeyError`. Não há erro de tipo em
tempo de execução, porque o checker já garantiu os tipos.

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
`bool` é um dos dois `$Bool` singleton e um `str` é o seu `$Str`. Um
objeto de classe é uma struct com `$vt` no cabeçalho. A classe de uma
referência sai de três testes. Nulo é `None`, `i31` é `int`, e o resto lê
`$vt`.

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
nenhuma classe ou método aparece em tempo de execução. Por isso ele
conhece todas as classes e todos os nomes de método.

Cada nome de método é um seletor, com um número global. O descritor de
cada classe é uma struct imutável de `funcref`, construída como constante,
com uma posição para cada seletor. Dois seletores que nunca aparecem na
mesma classe dividem a mesma posição, pela coloração de seletores. Uma
chamada `x.area()` com `x` de um tipo que não é exato lê `$vt`, lê a
posição de `area`, faz `ref.cast` para a assinatura e chama com
`call_ref`. Os operadores e os métodos especiais seguem o mesmo caminho,
e uma operação binária numa união segue o protocolo do Python, com
`__add__`, `__radd__` e `NotImplemented`.

Um protocol é estrutural, e o despacho por seletor serve a ele sem que as
classes tenham uma hierarquia comum. `isinstance` com um protocol é
recusado, como o Python já exige com `@runtime_checkable`. Quando uma
classe implementa um método com uma assinatura compatível mas de outra
representação, como `-> int` onde o protocol diz `-> int | str`, o
compilador gera um adaptador que converte o valor. A contravariância do
wasm também pede um adaptador quando uma subclasse sobrescreve um
método, porque a posição tem o tipo da classe que introduziu o método.

O jwonder (`../jwonder/docs/object-model.md` e
`interface-proposals.md`) mediu essas escolhas no V8. Um `funcref` dentro
de uma struct de GC é a forma mais rápida de despacho no V8, perto de
2 ns numa chamada polimórfica. Com o `$vt` e as posições imutáveis, o
`wasm-opt` desfaz o despacho com `--gsi` e `--directize`. O jwonder
escolheu uma itable por classe porque as interfaces de Java são nominais
e precisam de `instanceof` em tempo constante. Aqui os protocols são
estruturais e não têm `isinstance`, e a coloração de seletores serve
melhor.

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
   literal e a forma da literal.
2. No compilador, as uniões e os `T` usam a representação uniforme, e os
   programas como `[1, "a"]` e `list[int | str]` passam a rodar.
3. As classes ganham o `$vt` com as posições dos seletores, e os
   operadores e os métodos especiais despacham por elas.
4. Os genéricos passam a ter uma cópia por representação, no lugar da
   cópia por tipo de item.
5. As funções de ordem superior são especializadas pelo código do
   argumento.
6. As closures ganham o tipo por assinatura e o lambda lifting onde ainda
   faltarem.
