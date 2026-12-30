# behaviour: builtins.SystemExit.custom-code-attribute-controls-exit
class CustomExit(SystemExit):
    code = 7


raise CustomExit(0)
