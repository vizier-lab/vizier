# Browses the test page for about five minutes. Each step ends with a click, which the page
# reports to serve.mjs; that is where the times come from.
errors = []
done = 0
for i in range(120):
    try:
        browser_open(url="http://127.0.0.1:4791/")
        page = browser_read()
        ref = [e for e in page["elements"] if "Step" in str(e)][0]["ref"]
        browser_act(action="click", ref=ref)
        browser_read()
        browser_act(action="click", ref=ref)
        browser_screenshot(see=False)
        browser_act(action="click", ref=ref)
        browser_act(action="click", ref=ref)
        done += 1
    except Exception as e:
        errors.append(str(i) + ": " + str(e))
result = {"rounds": done, "errors": errors[:20]}
