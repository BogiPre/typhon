def parse(text, strict=False):
    if strict and not text:
        return None
    return [part for part in text.split(',')]
