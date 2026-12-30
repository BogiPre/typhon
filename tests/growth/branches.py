"""One function with many tests."""


def answer(question: str) -> int:
    # Repeated:
    if question == "question 0":
        return 0
    # Once:
    return -2


print(answer("question 0"), answer("other"))
