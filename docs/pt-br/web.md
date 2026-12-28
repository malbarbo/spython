O playground web permite usar o spython diretamente no navegador, sem instalar nada.


# Layout

A interface é dividida em dois painéis:

- **Painel do editor** (esquerda ou topo): onde você escreve o código Python
- **Painel do REPL** (direita ou embaixo): onde a saída é exibida

O layout inicial é escolhido automaticamente com base nas dimensões da tela: horizontal para telas largas e vertical para telas altas.


# Barra de ferramentas

- **Run** (▶): Formata e executa as definições
- **Stop** (■): Interrompe a execução
- **Tema** (☀): Alterna entre os temas claro e escuro
- **Layout**: Alterna entre layout horizontal e vertical
- **Nível**: Seleciona o nível de ensino (0-5)


# Atalhos de teclado

| Atalho | Descrição |
|--------|-----------|
| `Ctrl+r` | Executa as definições |
| `Ctrl+f` | Formata o código |
| `Ctrl+j` | Foca no painel do editor |
| `Ctrl+k` | Foca no painel do REPL |
| `Ctrl+d` | Mostra/esconde o painel do editor |
| `Ctrl+i` | Mostra/esconde o painel do REPL |
| `Ctrl+l` | Alterna entre layout horizontal e vertical |
| `Ctrl+t` | Alterna entre tema claro e escuro |
| `Ctrl+?` | Mostra a janela de ajuda |
| `Esc` | Fecha a janela de ajuda |


# Como usar

1. Escreva suas definições no painel do editor
2. Pressione `Ctrl+r` ou clique em **Run**
3. Use o REPL para avaliar expressões usando as definições

O botão **Run** (ou `Ctrl+r`) formata o código, verifica os tipos e anotações, executa os doctests e carrega as definições no REPL. Depois disso, você pode chamar as funções definidas no editor diretamente no REPL.

O REPL verifica tipos e anotações a cada entrada. Definições sem anotação ou com construções proibidas para o nível selecionado são rejeitadas antes da execução.


# Níveis de ensino

O seletor de nível na barra de ferramentas controla quais construções de Python são permitidas:

| Nível | Nome      | Construções adicionadas                                              |
|-------|-----------|----------------------------------------------------------------------|
| 0     | Funções   | `def`, `return`, escalares, indexação de `str`                       |
| 1     | Seleção   | `if`/`elif`/`else`, `x if c else y`                                  |
| 2     | Tipos de usuário | `class` (Enum / `@dataclass`), `match`                               |
| 3     | Repetição | literais de `list`, `for`, `while`, `+=`                             |
| 4     | Classes   | `class` com métodos, `dict`/`set`, compreensões, `lambda`            |
| 5     | Completo  | irrestrito (apenas anotações são exigidas)                           |

Os níveis 0 a 3 aplicam restrições extras focadas em erros comuns de
iniciantes, todas liberadas no nível 4:

- O teste de `if`/`elif`/`while`/ternário/`assert`, o guard de um `case` e
  os operandos de `and`/`or`/`not` precisam ter tipo `bool`.
- Valores `bool` não são aceitos em `+`, `-`, `*`, `/`, `//`, `%`, `**`,
  `<<`, `>>`, atribuição aumentada ou unário `+`/`-`.
- Um `int` ao lado de um `float` num operador aritmético é rejeitado, assim
  como um `int` atribuído, devolvido ou passado como `float`. `3 * r` com
  `r: float` se escreve `3.0 * r`, e `float(n)` transforma um `int` em
  `float`.
- Um `bool` atribuído, devolvido ou passado como `int` ou `float` é
  rejeitado, então `x: int = True` e uma função anotada com `-> int` que
  devolve `3 > 2` são erros.
- `a < b < c` precisa ser desmembrada com `and`.
- Uma expressão cujo resultado é descartado (que não seja chamada de função,
  docstring ou `...`) é rejeitada.
- Parâmetros de função não podem ter valores padrão.

A partir do nível 4, os números seguem o Python. Um `bool` numa conta vale
`0` ou `1`, como em `total += x > 0`, e um `int` vai onde vai um `float`.

Nos níveis 0 a 4, um valor só é comparado com outro do mesmo tipo, com `==`,
`!=`, `<`, `<=`, `>` e `>=`. `bool`, `int` e `float` são três tipos, então
`x > 0` com `x: float` é erro, e o jeito de escrever é `x > 0.0`. O tipo
`int | float` é o mesmo que `float`. Um valor do tipo `int | None` pode ser
comparado com um `int`, e uma instância de uma classe, com uma de uma classe
base dela. O `in` só procura um valor do tipo dos itens, então `"1" in [1, 2]`
é erro.

Em todos os níveis, um expoente `float` precisa de uma base que nunca é
negativa, porque o Python dá um número complexo para `(-8) ** 0.5`. Então
`a ** 0.5` com `a: float` é erro, e o jeito de escrever é `math.sqrt(a)`.
`16.0 ** 0.5` e `x ** 2.0` são aceitos. Uma potência de dois `int` pode ser
um `float`, porque `2 ** -1` é `0.5`, e uma mensagem de erro mostra o tipo
dela como `float`. Então `x: int = 2 ** n` é erro, e `int(2 ** n)` é o jeito
de escrever quando `n` nunca é negativo.

Em todos os níveis, o `is` precisa de `None` de um dos lados, ou de objetos
cuja identidade o Python fixa, como membros de um `Enum`, instâncias de uma
classe e listas. Com números, strings, `bytes` e tuplas, saber se dois
valores iguais são o mesmo objeto depende da implementação, então `n is 0` é
erro, e o jeito de escrever é `n == 0`. Nos níveis 0 a 4, `b is True` também
é erro, e o jeito de escrever é `b`. No nível 5, o `is` aceita um `bool` de um
dos lados, como em `x is True` com `x: bool | None`.

O spython também verifica o estilo do código. Nos níveis 0 a 4, um problema de
estilo é um erro. No nível 5 é um aviso: a mensagem aparece e o programa
executa.

- O nome de uma função, de um parâmetro e de uma variável dentro de uma função
  fica em minúsculas, o nome de uma classe fica como em `ContaBancaria`, e o
  nome de um membro de `Enum` fica em maiúsculas.
- O primeiro parâmetro de um método é `self`, e o de um `@classmethod` é `cls`.
- `x == None` se escreve `x is None`, e `b == True`, com um `bool`, se escreve
  `b`.
- `not x in xs` se escreve `x not in xs`, e `not x is None` se escreve
  `x is not None`.
- Um `if` que só devolve `True` ou `False` se escreve como o `return` da
  condição.
- Uma f-string tem pelo menos um lugar entre chaves, e um `pass` fica sozinho
  no seu bloco.


# Comandos do REPL

`:type` — Mostra o tipo estático de uma expressão sem avaliá-la:

```
>>> :type 1 + 2
int
>>> :type [1, 2, 3]
list[int]
```

`:time` — Avalia uma expressão e mostra o tempo de execução:

```
>>> :time 2 ** 100000
... número grande ...
Time: 5 ms
```


# Temas

O playground suporta dois temas baseados no editor Zed:

- **One Light** -- tema claro (padrão)
- **One Dark** -- tema escuro

A preferência é salva no navegador.
