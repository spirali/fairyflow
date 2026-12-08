# ff

`ff` in the console, and `import fairyflow as ff` in project code: the expression language's
functions, and the decorators that register Python functions and component generators.

Two of its members are documented on other pages: `ff.Point` is [`Point`][fairyflow.Point], for
`p: ff.Point` parameters, and `ff.GenContext` is [`GenContext`][fairyflow.GenContext], the type
of a generator's first parameter (`c: ff.GenContext`).

`ff.BUILTIN_FUNCTIONS` holds the names of the expression language's own functions, which a
registered Python function cannot take.

::: fairyflow
    options:
      show_root_heading: false
      members:
        - pi
        - tau
        - Color
        - CycleError
        - abs
        - acos
        - allow_break
        - asin
        - atan
        - atan2
        - ceil
        - clamp
        - color
        - component
        - components
        - cos
        - deg
        - distance
        - floor
        - function
        - function_stats
        - functions
        - if_
        - length
        - lerp
        - max
        - min
        - mix
        - normalize
        - polar
        - pow
        - rad
        - range
        - register_component
        - register_function
        - rotate
        - round
        - sin
        - sqrt
        - stale
        - str
        - tan
        - unregister_component
        - unregister_function
        - update_stale
