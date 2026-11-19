const GRID = [
  ["top_left", "top", "top_right"],
  ["left", "center", "right"],
  ["bottom_left", "bottom", "bottom_right"],
];

/** A 3×3 grid of dots; the chosen one is solid (design 7c). */
export function DotGrid({
  value,
  onPick,
  disabled,
  testId,
}: {
  value: string | null;
  onPick: (name: string) => void;
  disabled?: boolean;
  testId: string;
}) {
  return (
    <div data-testid={testId} className="grid w-[54px] grid-cols-3 gap-[6px] p-[2px]">
      {GRID.flat().map((name) => (
        <button
          key={name}
          type="button"
          disabled={disabled}
          data-anchor={name}
          aria-label={name}
          aria-pressed={value === name}
          title={name}
          onClick={() => onPick(name)}
          className={`h-[10px] w-[10px] rounded-full border ${
            value === name ? "border-accent bg-accent" : "border-neutral-500 hover:border-accent"
          }`}
        />
      ))}
    </div>
  );
}
