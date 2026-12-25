-- Each player greets the server, which tells the others.

transport "udp"
rate(30)

message("hello", {
    from = "client",
    reliable = true,
    fields = {
        { "text", "text" },
    },
})

message("news", {
    from = "server",
    reliable = true,
    fields = {
        { "player", "u8" },
        { "text", "text" },
    },
})

on_start("client", function()
    send("hello", { text = "Hello!" })
end)

on_receive("hello", function(values, player)
    send("news", { player = player, text = values.text })
end)

on_receive("news", function(values)
    log("Player " .. values.player .. ": " .. values.text)
end)
