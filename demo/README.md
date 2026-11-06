# Demo assets

For demonstrations only; never ship or expose them in production.

`demo/bank-app/index.html` is a self-contained imitation of a bank face-enrollment screen.
The gateway serves it at `/demo/bank` only when built with the `demo` cargo feature.
The camera needs an HTTPS or localhost origin.
