"""Shared by trace.py and sabotage_driver.py, which runs on its own inside the sandbox."""

import ast


def needs_the_object(node: ast.AST) -> list[ast.expr]:
    """Children for which a stand-in would not do: operands of `is`, the bases of a class and what is indexed. Neither gives the case a second name."""
    if isinstance(node, ast.Subscript):
        return [node.value]
    if isinstance(node, ast.ClassDef):
        return node.bases
    if isinstance(node, ast.Compare) and any(isinstance(operator, ast.Is | ast.IsNot) for operator in node.ops):
        return [node.left, *node.comparators]
    return []
