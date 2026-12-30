if [[ -r ~/.bashrc ]]; then
    . ~/.bashrc
fi

for __vibeterm_keymap in emacs vi-insert; do
    bind -m "$__vibeterm_keymap" '"\e[127;5u": backward-kill-word'
    bind -m "$__vibeterm_keymap" '"\e[3;5u": kill-word'
done 2>/dev/null
unset __vibeterm_keymap

__vibeterm_number() {
    local HISTTIMEFORMAT= number line

    read -r number line < <(builtin history 1)
    builtin printf '%s' "${number-}"
}

__vibeterm_line() {
    local HISTTIMEFORMAT= number line

    line=$(builtin history 1)
    line=${line#"${line%%[![:space:]]*}"}
    number=${line%%[[:space:]]*}
    number=${number%\*}
    line=${line#*[[:space:]]}
    line=${line#"${line%%[![:space:]]*}"}

    if [[ -n $line && $number != "${__vibeterm_known-}" ]]; then
        line=${line//%/%25}
        line=${line//;/%3B}
        line=${line//$'\n'/%0A}
        line=${line//[[:cntrl:]]/ }
        builtin printf ';cmdline_url=%s' "$line"
    fi
}

__vibeterm_ended() {
    local code=$? folder

    builtin printf '\e]133;D;%s\a' "$code"

    if [[ $PWD != *[[:cntrl:]]* ]]; then
        folder=${PWD//%/%25}
        folder=${folder//\#/%23}
        folder=${folder//\?/%3F}
        builtin printf '\e]7;file://%s%s\a' "${HOSTNAME-}" "$folder"
    fi

    __vibeterm_known=$(__vibeterm_number)
    __vibeterm_known=${__vibeterm_known%\*}
    return "$code"
}

__vibeterm_begins() {
    local code=$?

    if [[ ${PS1-} != *'133;A'* ]]; then
        PS1='\[\e]133;A\a\]'${PS1-}
    fi

    return "$code"
}

if [[ "${PS1-}${PS0-}${PROMPT_COMMAND[*]-}" != *'133;'* ]]; then
    PS0=${PS0-}'\e]133;C$(__vibeterm_line)\a'

    if ((BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] >= 501)); then
        PROMPT_COMMAND=(__vibeterm_ended "${PROMPT_COMMAND[@]}" __vibeterm_begins)
    else
        __vibeterm_prompt=${PROMPT_COMMAND-}

        while [[ $__vibeterm_prompt == *[[:space:]\;] ]]; do
            __vibeterm_prompt=${__vibeterm_prompt%?}
        done

        if [[ -z $__vibeterm_prompt ]]; then
            PROMPT_COMMAND="__vibeterm_ended; __vibeterm_begins"
        elif [[ $__vibeterm_prompt == *\& ]]; then
            PROMPT_COMMAND="__vibeterm_ended; $__vibeterm_prompt __vibeterm_begins"
        else
            PROMPT_COMMAND="__vibeterm_ended; $__vibeterm_prompt; __vibeterm_begins"
        fi

        unset __vibeterm_prompt
    fi
fi
