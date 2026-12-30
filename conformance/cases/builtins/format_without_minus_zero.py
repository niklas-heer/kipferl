# behaviour: builtins.format.option-z-drops-the-sign-of-zero
print(f"{-0.0:z.2f} {-0.001:z.2f} {-0.006:z.2f} {-0.0:+z.1f} {-0.0: z.1f} {-1e-10:z.1e} {-0.0:z} {-0.0001:z.1%} {-0.0:*>+z8.1f}")
for value, spec in [(1, "zd"), ("a", "z"), (1.5, ".2zf"), (1.5, "z+.1f")]:
    try:
        print(format(value, spec))
    except ValueError as error:
        print(type(error).__name__, error)
