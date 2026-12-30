"""Everything in one file, and without types."""


def join(words, by=", "):
    return by.join(words)


def count(words):
    found = {}
    for word in words:
        found[word] = found.get(word, 0) + 1
    return found


def main():
    import optparse

    print(optparse.OptionParser().parse_args())


if __name__ == "__main__":
    main()
