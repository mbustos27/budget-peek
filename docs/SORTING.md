# Sorting stores without typing

`peek spend guess` prints each store that has no category yet and what is known about it. `peek spend guess --save` makes a
rule for each one with a clear answer, and `peek spend undo` takes them back. Your own rules always win, and only the
categories your budget already has are used.

It asks three helpers in this order, and each one only gets what the one before left open.

| Helper | Knows | At first | Online |
|---|---|---|---|
| Built-in list | About 4,000 US chains, online services and odd bank names | on | no |
| Map file | Local shops in an area you choose | off | no, after you download the file |
| Local model | Guesses from the name | off | no, it runs on this computer |

`peek spend guess-with` prints which ones are on.

## The map file

Overture Maps gives away a file of places for any area. Its Python tool downloads one box, given as west, south, east,
north:

```
pip install overturemaps
overturemaps download --bbox=-97.80,30.20,-97.65,30.35 -f geojsonseq --type=place -o places.geojsonseq
peek spend guess-with --map places.geojsonseq
```

A shop counts when the bank's text starts with its whole name. When places with one name sell different things, it stays
open. `--no-map` turns it off. The [data has its own licenses](https://docs.overturemaps.org/attribution/).

## The local model

[Ollama](https://ollama.com) runs free language models on your own computer. budget-peek does not include or download one.
With Ollama running and a model in it:

```
peek spend guess-with --model NAME
```

- The model gets store names and your category names. It gets no amounts, dates or balances.
- budget-peek only talks to Ollama on this computer, and refuses any other address and Ollama's
  cloud models.
- Its answers are guesses, and it can be sure and wrong. Run `peek spend guess` first to read them, then add `--save`.
- `qwen3-vl:8b-instruct` was tried and did better than `llama3`. It needs about 6 GB of memory, and 20 stores can take a minute.
  Smaller models such as `qwen3:1.7b` need less, and are not tested.
- `--no-model` turns it off. Ollama on another port: set `ollama` in `guess.json` in the data folder.
