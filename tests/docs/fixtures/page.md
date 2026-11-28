# Fixture page

```fairyflow
Rect(x=1)
```

Plain code is never run:

```python
Rect(x=2)
```

!!! note
    ```fairyflow-shot typed="sel.x = 10" crop="console"
    rect1.select()
    ```

````markdown
```fairyflow
Rect(x=3)
```
````

```fairyflow show="cues" hl_lines="1"
Rect(x=4)   
cue()
```
