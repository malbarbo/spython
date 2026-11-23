# Plano: o modelo de objeto do Python, com especialização pelos tipos

Este plano muda a base do [backend WasmGC](plano-backend-wasmgc.md). O
usuário o decidiu em 22/nov/2026, no meio do item 24a da [fatia
7](plano-fatia-7-linguagem.md), e ele vale antes do resto da fatia.

## Por que mudar

O backend nasceu especializado. Cada valor tinha a representação do seu
tipo exato, e o objeto genérico entrou depois, como exceção. O backend
já representa uma união pelo valor uniforme, mas recusa os operadores, a
ordem e os métodos sobre ela. Por isso um programa como `max(x, 1.5)`
com `x: int` tinha que ser recusado pelo checker. O item 24a mostrou o custo disso. A regra "uma
variável de tipo não junta tipos sem relação" teve que ser fechada nos
argumentos, nas literais, nas literais aninhadas, nos operadores, nos
stubs e nos retornos, e cada caminho fechado abria outro. O ty foi
desenhado em torno de uniões, e a regra brigava com ele em cada caminho
de inferência.

A mudança inverte a ordem. Todo valor é um objeto, com a semântica do
Python, e o compilador especializa onde o tipo é exato. O checker deixa
de proteger o compilador e só recusa o que é erro ou escolha da
linguagem.

## O objetivo

O objetivo do projeto também muda. A base compila Python de verdade, e
os níveis do aluno são restrições sobre ela, como hoje. O primeiro alvo
é o pygments (`../pygments`), que já foi portado para o `spython
check` sem metaclasses, sem `__getattr__` e com os tokens numa árvore
fechada. Ele roda compilado quando o `pygmentize` dá a mesma saída que
no CPython. O teste final é a stdlib do Python, podada no que adiciona
campos em tempo de execução, checada contra o typeshed sem modificações.
Esse alvo pode não ser alcançável, e ele serve para guiar as escolhas da
base.

## A linguagem

O checker continua rígido. Um programa só roda se os tipos conferem, sem
`Any` e sem `Unknown`, e sem as saídas que o ty deixa abertas. `Any`
pode entrar depois, com um despacho por nome em tempo de execução, mas
fica de fora por enquanto. O engine
recusa `cast`, `@no_type_check`, `TYPE_CHECKING` e todo comentário
`# type: ignore` ou `# ty: ignore`, inclusive o do topo do arquivo. Para
os comentários, ele desliga `respect-type-ignore-comments` no ty, e um
lint novo recusa os três primeiros. Toda função tem assinatura, e todo
campo de classe tem tipo. Uma classe não ganha campos novos em tempo de execução.

O que o ty resolve para uma união tem que funcionar em tempo de
execução. `[1, "a"]` é uma `list[int | str]`, e `pair(1, "a")`, com
`def pair[T](a: T, b: T) -> list[T]`, dá `list[int | str]`. A regra da
junção sai.

A base segue o Python nos números. Um `bool` é um `int`, um parâmetro
`float` aceita um `int`, como o PEP 484 diz, e `int ** float` vale. O
typeshed fica sem modificações nessas partes. Três regras ficam como
escolha dos níveis do aluno, em lints do engine: um `bool` não entra em
aritmética, um `int` não vira `float` sem `float()`, nem num operador
nem num parâmetro, e `int ** float` é recusado. Na base, um `int`
anotado pode guardar um `bool`, e um `float` anotado pode guardar um
`int`, que o CPython imprime como `1` e não `1.0`. A representação de
cada lugar segue os valores que chegam a ele, como diz a seção A
representação.
Um genérico que junta `int` e `float`, como `max(x, n)`, `sum([1.5], 0)`
ou `[1, 2.5]`, segue o CPython. O resultado é `int | float`, no valor
uniforme, com o `float` em caixa, e `max(2.5, 3)` dá `3`. A cópia com
`f64` entra só onde o tipo é `float` exato.

O checker não pega todo erro de tipo. O que ele deixa passar lança o
`TypeError` do CPython, com a mesma mensagem, como a ordem entre tipos
sem relação em `sorted([1, "a"])`, uma chave sem hash, um formato sem
`__format__` e `NotImplemented` dos dois lados de um operador. Os outros
erros de tempo de execução também são os do Python, como
`ZeroDivisionError`, `IndexError` e `KeyError`.

### Classes

A herança é simples. Uma classe do aluno não herda de uma classe dos
builtins, exceto `Exception` e as suas subclasses. `Enum` e `@dataclass`
continuam. Uma classe com dois pais é recusada com uma mensagem própria.
O pygments não precisa de mais que isso.

`Generic[T]` e `Protocol` não contam como pais, e `class C(Base,
Generic[T])` tem um pai. Um `Protocol` do aluno é um tipo estrutural,
como `Iterable[T]` em `compiler/src/lower/structural.rs`. O valor fica no
valor uniforme, e a chamada de um método tem um braço para cada classe do
programa que tem esse método. Um protocolo com `__call__`, como o
`Callback` do pygments, também aceita uma função, e a chamada é a da
closure. `isinstance` com um `Protocol` é recusado, mesmo com
`@runtime_checkable`. `NamedTuple` continua como tupla e não aceita outro
pai. `TypedDict` fica de fora até a stdlib pedir.

Um campo é todo atributo que um método da classe atribui em `self`, e
não só no `__init__`. Um campo pode ficar sem valor, e lê-lo assim
lança o `AttributeError` do CPython, `'P' object has no attribute 'z'`.
Um campo sempre tem valor quando, em toda classe concreta que o tem, o
`__init__` o atribui em todo caminho antes de qualquer leitura de
`self`. A análise do programa segue, para cada classe concreta, a cadeia
de `__init__` pelas chamadas a `super().__init__()`, e uma chamada a um
método de `self` antes da atribuição conta como leitura. Assim, com
`class Q(P)` e um `__init__` de `Q` que não chama o de `P`, os campos de
`P` podem ficar sem valor. Todo campo fica direto, inclusive um `i32` ou
um `f64`. Uma classe com campos que podem ficar sem valor ganha um campo
`i32` de bits, um por campo desses. A escrita liga o bit, e a leitura o
testa e lança o `AttributeError`. Assim um contador iniciado num
`reset()` não aloca.

`getattr` e `hasattr` olham a classe exata do objeto, como o CPython.
Cada classe ganha uma busca de atributo por nome, em que o nome é um
campo, um método, que dá o método ligado, um atributo de classe ou nada.
Com um nome literal, a busca se dobra na compilação, e sobra o despacho
pela classe exata. Assim, com `x: Base = Sub()` e `self.extra` só em `Sub`,
`hasattr(x, 'extra')` dá `True`. Um nome que falta, ou um campo sem
valor, dá `False` no `hasattr`, o default no `getattr` com default e o
`AttributeError` do CPython no `getattr` sem default. `setattr` com um
nome literal é a atribuição `x.nome = v`, e o checker a recusa quando o
nome não é campo do tipo de `x`, porque os campos são fixos.
Com um nome que não é literal, como `getattr(ttype, ttype_)` em
`lexers/rawtoken.py` do pygments, a chamada é recusada até o despacho
por nome, que usa a mesma busca.

Construir um objeto segue o `type.__call__` do CPython, que chama
`__new__` e depois `__init__`. O `object.__new__` do prelude aloca o
objeto. O `BaseException.__new__` do prelude também guarda os argumentos
do construtor em `args`, e `super().__init__(...)` os troca. Só o
`__new__` do aluno fica de fora. `str`, `repr` e o traceback leem
`args`, e por isso `str(E(5))` dá `'5'` e `repr(E(5))` dá `'E(5)'` mesmo
quando o `__init__` de `E` não passa `5` adiante, como no CPython. O
item 46 da fatia 7, as exceções no prelude, implementa isso.

Uma classe do aluno pode definir estes métodos especiais:

- os aritméticos (`__add__`, `__sub__`, `__mul__`, `__truediv__`,
  `__floordiv__`, `__mod__`, `__pow__`, `__neg__`, `__pos__`, `__abs__`,
  `__and__`, `__or__`, `__xor__`, `__lshift__`, `__rshift__` e
  `__invert__`), com as versões refletidas e as in-place, pelo protocolo do
  `NotImplemented`;
- os de comparação (`__eq__`, `__ne__`, `__lt__`, `__le__`, `__gt__` e
  `__ge__`), com a reflexão do Python, e `__hash__` pela regra do Python,
  em que uma classe que define `__eq__` sem `__hash__` não tem hash;
- os de conversão (`__bool__`, `__str__`, `__repr__`, `__format__`,
  `__int__`, `__float__`, `__index__` e `__round__`);
- os de contêiner (`__len__`, `__iter__`, `__next__`, `__contains__`,
  `__getitem__`, `__setitem__`, `__delitem__` e `__reversed__`);
- `__call__`.

Valem as quedas do CPython. `__bool__` cai em `__len__`, `__iter__` cai
em `__getitem__` até um `IndexError`, `__contains__` cai na iteração,
`reversed` cai em `__len__` com `__getitem__`, `__str__` cai em
`__repr__`, e `format(x, "")` cai em `str(x)`.

O `repr` padrão, o `id` e o `hash` padrão vêm do campo `i32` de
identidade da [fatia 7](plano-fatia-7-linguagem.md), que recebe o número
no primeiro uso. O número cresce de 16 em 16, como um endereço alinhado,
e o `hash` padrão é `id >> 4`, como no CPython, e assim objetos
numerados em seguida têm hashes diferentes. O hash de um método ligado
também pede o campo, porque usa a identidade de `self`. `id` de um
`int`, de um `float` ou de um `str` é recusado, pelo mesmo motivo do
`is`.

`@property` entra. Ficam de fora `__getattr__`, `__setattr__`,
`__getattribute__` e `__delattr__`, os outros descritores, o `__new__` do aluno, as
metaclasses, `__init_subclass__`, `__class_getitem__` e `__del__`.
`__lshift__`, `__rshift__`, `__invert__` e `__round__` são do item 38 da
fatia 7 e entram no passo 3, quando os operadores passam a despachar pelo
item 32. A stdlib vai pedir a herança
múltipla com o MRO C3, `__new__` e os descritores, e eles entram depois
do pygments, pelo mesmo despacho. A herança múltipla com o MRO C3,
inclusive com campos em mais de uma base, substitui o item 42 da fatia 7.

O que fica de fora é recusado pelo compilador, com o `unsupported` que
nomeia o recurso, como já acontece hoje. O checker só recusa o que é
erro de tipo ou o que está em "A linguagem".

### Funções

Uma função, um método ligado e um objeto com `__call__` são valores de
tipo `Callable`. A captura de uma closure segue o Python, por referência.
Uma lambda com parâmetros só aparece onde o contexto dá um tipo
`Callable`, como `key=` ou uma atribuição anotada. Sem contexto, os
parâmetros dela ficariam `Unknown`, e a regra do `Unknown` já a recusa.
Uma lambda sem parâmetros tem o tipo do corpo e não precisa de contexto.
Uma função aninhada tem
assinatura como as outras. `nonlocal` e `global` entram.

## A análise do programa

O mundo é fechado. O compilador vê o programa inteiro e o prelude, e
nenhuma classe ou método aparece em tempo de execução. Isso vale para um
programa, compilado inteiro de uma vez. O REPL fica para o fim, com um
projeto próprio.

Por isso uma análise só, um ponto fixo sobre o programa inteiro, dá para
cada lugar o conjunto das classes de tempo de execução que podem chegar
a ele, como a análise de pontos-para do GraalVM Native Image. Um lugar é
uma variável, um parâmetro, um retorno, um campo, os itens de uma
coleção criada num ponto do programa ou o `T` de uma cópia. Os braços de
um despacho são o conjunto no receptor, com a busca de métodos na
hierarquia. A representação de um lugar sai do conjunto, e `{int}` fica
em `i32` e `{int, bool}` no valor uniforme. O campo de identidade existe
nas classes que chegam a `id`, ao `hash` padrão ou ao `repr` padrão, e
um campo que pode ficar sem valor é mais um fato da mesma análise. Ela
substitui o RTA, e cada caminho novo, como um contêiner ou um `T`, entra
nela uma vez só.

A análise também guia a única forma de cópia de função. Uma função ganha
uma cópia por contexto de chamada, e a chave da cópia é o que a análise
sabe dos argumentos, como a representação de cada um, a classe exata
quando há uma só e o código de uma closure conhecida. A cópia de um
parâmetro `float` que recebe um `int`, a cópia de um genérico por
representação e a cópia de uma função de ordem superior pelo código do
argumento são casos dessa regra. Há um limite só de cópias por função,
como as 32 do Gleam, e além dele a função usa a cópia de referência.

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

Na referência, `==`, `hash` e `<` são numéricos entre `i31`, `$Float` e
`$Bool`, como no CPython. `hash(True) == hash(1) == hash(1.0)`, e uma
chave `True` acha a entrada da chave `1`. `isinstance(x, int)` e
`case int()` aceitam um `$Bool`. A comparação entre números fica nos
braços builtin do despacho, e não num método de classe.

Um contêiner compara os itens com identidade antes de `==`, como o
CPython. Para um `float`, sem caixa ou com uma caixa nova a cada entrada
numa referência, a identidade é a igualdade dos bits do `f64`. Assim um
`nan` acha a si mesmo em `x in [x]` e em `{x: 1}[x]`. Isso diverge do
CPython em dois casos, porque um `float` não tem identidade própria. No
primeiro, dois `nan` criados separadamente, com os mesmos bits, se acham
dentro de um contêiner. No segundo, o `hash` de um `nan` vem dos bits, e
não da identidade como no CPython 3.10 em diante, e `hash(a) == hash(b)`
dá `True` para dois `nan` separados. Isto substitui a decisão 8 da
[fatia 6](plano-fatia-6-classes.md), em que o `hash` de `nan` era 0 e um
`nan` nunca era igual num contêiner. O `is` direto entre `float`
continua recusado pelo lint `is-comparison`.

Um valor de tipo exato fica direto. `int` e `bool` são `i32`, e `float` é
`f64`, nas variáveis locais, nos parâmetros, nos retornos e nos campos. O
tipo exato de um lugar vem dos valores que chegam a ele, e não da
anotação, porque na base um `int` anotado aceita um `bool` e um `float`
anotado aceita um `int`. A análise do programa acha os lugares a que
pode chegar um `bool` onde se espera um `int`, ou um `int` onde se
espera um `float`. Esses lugares ficam no valor uniforme, e `self.x: float = 1` seguido de
`print(self.x)` imprime `1`. Um parâmetro ganha uma cópia da função por
representação do argumento. Com os lints dos níveis,
nenhum desses valores chega, e todo lugar fica direto sem que o
compilador precise saber o nível. O valor só vai
para a referência quando entra numa união, numa coleção de itens de
referência ou num `T`. Uma operação entre tipos exatos sai direta, sem
despacho.

O `int` fica em 31 bits até o pygments rodar, que não precisa de mais.
Cada operação passa por um teste de estouro, que lança `OverflowError`
onde o CPython lança e para o programa nos outros casos. O inteiro de
precisão arbitrária entra depois do pygments e antes da stdlib. Ele muda
a representação exata do `int`, porque um `i32` num campo ou num array
não tem onde guardar o valor grande. O `IntRepr` ganha uma variante,
como um `(ref eq)` com `i31` e `$BigInt` ou um `i64` com escape, e a
escolha se mede no V8.

## O despacho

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
braços são as classes que a análise do programa encontra. `isinstance` com um protocol é
recusado, como o Python já exige com `@runtime_checkable`. Quando uma
classe implementa um método com uma assinatura compatível mas de outra
representação, como `-> int` onde o protocol diz `-> int | str`, o braço
chama uma adaptadora.

Todo corpo de função ou de método compila com a própria assinatura wasm,
e uma chamada que conhece o corpo, como a de um método com a classe
exata, chama o corpo direto. Onde um lugar espera outra assinatura, ele
chama uma adaptadora gerada, que converte cada argumento para a
representação do corpo, completa os defaults, chama o corpo e converte o
retorno. Os lugares são o braço de despacho de uma sobrescrita, o braço
de um protocol e a closure de um `Callable`. A sobrescrita pode estreitar
o retorno, devolver a tupla por valor do item 22, ou ter um parâmetro a
mais com default ou de tipo mais largo, que o ty aceita. O pygments faz
isso, e `RegexLexer.get_tokens_unprocessed(self, text, stack=('root',))`
sobrescreve `Lexer.get_tokens_unprocessed(self, text)`. Quando as duas
assinaturas coincidem, a adaptadora não existe e o braço chama o corpo.
Assim `B().par()`, com `B` exato, devolve o `i32` do corpo, e o V8 põe
em linha a adaptadora de um braço.

O protocolo dos operadores fica escrito uma vez no prelude, em Python,
nas funções `binary_op`, `inplace_op` e `richcompare`, que espelham o
`abstract.c` e o `object.c` do CPython. A cópia por contexto especializa
essas funções em cada ponto, e entre tipos exatos sobra a operação
direta. O protocolo segue o CPython em cinco regras, e cada uma ganha um
teste que compara com ele no passo 3. Numa operação aritmética,
se o operando da direita é de uma subclasse do da esquerda e sobrescreve
o método refletido, ele roda primeiro, e `V(1) + W(2)`, com `W(V)`
definindo o próprio `__radd__`, chama `W.__radd__`. Um `__radd__` só
herdado não conta, e com `class W(V): pass` a mesma soma chama
`V.__add__`. Numa comparação, basta a direita ser de uma subclasse
estrita, e `V(1) == W(2)` chama primeiro o `__eq__` de `W`, mesmo
herdado. Sem `__iadd__`, `t += x` vira `t = t + x`, e por isso
`ys = xs; xs += [2]` muda `ys` e `u = t; t += (2,)` não muda `u`.
`__ne__` devolve `not __eq__`, a menos que `__eq__` devolva
`NotImplemented`. Um `==` com `NotImplemented` dos dois lados cai na
identidade, e um `<` com `NotImplemented` dos dois lados lança
`TypeError`. `<` reflete em `>`, `<=` em `>=`, e `==` e `!=` refletem em
si mesmos. Fora do protocolo, o `__eq__` que o compilador gera para uma
dataclass exige a mesma classe exata, e `A(1) == B(1)` dá `False` quando
`B` herda de `A`.

Uma tabela de seletores, com coloração em mundo fechado, fica como
mecanismo possível do `emit/dispatch.rs` para um ponto com muitos
implementadores sem relação, como um protocol ou um `T`. Ela só entra se
uma sondagem no V8 a favorecer.

## Genéricos

Uma função ou classe genérica tem uma cópia por representação de valor,
e não uma por tipo. `float` tem uma cópia em que `T` é `f64`, e todos os
outros tipos dividem uma cópia em que `T` é um `(ref null eq)` e as
operações sobre `T` despacham. Assim `List[float]` guarda `f64`, e
`sum`, `max` e um laço numérico sobre ela não alocam nem despacham. Pela
análise do programa, a cópia `f64` só serve quando nenhum `int` pode
chegar a `T`. É o que o .NET faz, com uma cópia por tipo de valor e uma
para todas as referências. Uma `List[int]` fica na cópia de referência,
em que o `i31ref` não aloca, e um `True` guardado nela continua `True`.
Uma cópia em que `T` é `i32` só entra se a medida do passo 4 no V8
mostrar ganho, e então só onde nenhum `bool` pode chegar a `T`. O
inteiro de precisão arbitrária também pesa nessa escolha. Isto substitui a decisão de 21/nov da fatia 7
sobre `int` e `bool` nas coleções.

Uma coleção de itens `i32` ou `f64` passa como ela mesma onde o tipo
pede itens de referência, como `Sequence[float | str]`,
`Iterable[object]` ou `object`, o que o ty aceita pela covariância. O
valor é o mesmo objeto, e os métodos chegam pelo despacho da classe
exata, como `List[float]`, que encaixota cada item lido. Assim a
identidade e a mutação valem dos dois lados. Quando a análise mostra que
só uma `List[float]` chega ao parâmetro, a função ganha a cópia com
itens `f64`, e a visão de referência fica para o parâmetro em que chegam
representações misturadas.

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
Um método ligado é uma closure que captura `self`, com `==` e `hash`
pelo par da função e de `self`, este comparado por identidade, como no
CPython. Cada acesso `a.m` cria uma closure nova, e por isso
`a.m == a.m` dá `True` e `a.m is a.m` dá `False`, como no CPython. Uma
variável capturada vive numa célula, que a função e o código em volta
dividem. Ela é copiada quando tem uma só ligação, fora de um laço, e um
valor em cada captura, porque então o valor não muda depois da captura,
como `compiler/src/lower/capture.rs` já decide.

O Gleam monomorfiza por tipo, e o spython copia por representação. Por
isso uma função passada onde o `Callable` tem outra assinatura no wasm
ganha uma closure com a adaptadora da seção O despacho, que guarda a
original e converte os argumentos e o resultado. Isso cobre uma outra representação, como
`(i32) -> i32` na cópia de referência de `apply[T, R]`, uma função
`-> None`, que não devolve valor no wasm, e a variância do `Callable`.
`==`, `hash`, `is` e `repr` da adaptadora são os da original. Um objeto
com `__call__` passa como ele mesmo, e a chamada por um `Callable`
despacha pelo `__call__` da classe.

Uma função de ordem superior é especializada pelo código do argumento
quando ele é conhecido no ponto da chamada, como uma lambda literal, o
nome de uma função ou um método de classe exata. Em
`sorted(xs, key=lambda p: p.idade)`, a cópia de `sorted` chama o `key`
com um `call` direto, que o V8 pode pôr em linha. O valor passado
continua sendo a mesma closure.

## A ordem

O backend atual evolui em passos, e cada passo mantém verdes os testes
que comparam com o CPython. O alvo de cada passo é o pygments.

1. No fork do ruff, saem as junções de variáveis de tipo, os itens de
   literal, a forma da literal e as mudanças numéricas dos stubs, e o
   typeshed volta ao do upstream. No engine, as três regras numéricas
   viram lints dos níveis, e as saídas do checker se fecham. O spython
   passa a usar o novo commit do fork, e o trabalho do 24a sem commit
   sai. Um programa que o checker passa a aceitar e o compilador ainda
   recusa vira um probe pendente em `compiler/tests/run/probes.rs`, que
   o passo 2 liga.
2. Os operadores, a ordem e as chamadas de método sobre um valor
   uniforme despacham pela classe, e saem as recusas `unsupported` de
   `expr.rs`, `special.rs`, `tuple.rs` e `mod.rs`. A análise do
   programa entra no lugar do RTA e decide a representação de um lugar
   `int` ou `float`, e um parâmetro `float` aceita um `int`, pela cópia
   por representação.
3. O item 32 da fatia 7 junta o despacho em `emit/dispatch.rs`, sem
   mudar a saída, e os operadores e os métodos especiais passam a
   despachar por ele.
4. Os genéricos passam a ter uma cópia por representação, no lugar da
   cópia por tipo de item, com uma medida no V8 que decide se a cópia
   `i32` entra.
5. As funções, as classes genéricas e os protocolos do aluno compilam.
6. As closures ganham `nonlocal`, o método ligado e o lambda lifting
   (itens 43 e 45 da fatia 7).
7. As funções de ordem superior são especializadas pelo código do
   argumento.
8. Os geradores, antecipados da fatia 11.
9. O `re` vira um builtin sobre um motor de regex compilado para wasm,
   como `compiler/builtins`. O candidato é o `sre_engine` do RustPython,
   com licença MIT e a semântica do `re` do CPython.
10. O pygments roda até o `pygmentize` dar a saída do CPython.

Os itens pendentes da fatia 7 entram assim. O 32 e o 38 entram no passo
3, o 39 e o 41 no passo 5, com os protocolos, o 43, o 44 e o 45 no passo
6, e o 50 no passo 8, com os geradores. O 42 sai, substituído pela
herança múltipla, e o 24a sai, revogado por este plano. Os outros, de 24
a 31, de 33 a 37, o 40, de 46 a 49 e de 51 a 56, entram entre os passos 3 e 10, na ordem da fatia 7, porque o
pygments usa quase todos.

Depois do pygments vêm o inteiro de precisão arbitrária, a herança
múltipla, o `__new__` do aluno, os descritores e a stdlib.
