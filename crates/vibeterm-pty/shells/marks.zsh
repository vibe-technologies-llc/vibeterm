if [[ -n ${VIBETERM_ZDOTDIR+said} ]]; then
    export ZDOTDIR=$VIBETERM_ZDOTDIR
    unset VIBETERM_ZDOTDIR
else
    unset ZDOTDIR
fi

if [[ -o interactive ]]; then
    _vibeterm_ended() {
        print -rn -- $'\e]133;D;'$?$'\a'
    }

    _vibeterm_begins() {
        print -rn -- $'\e]133;A\a\e]7;file://'${HOST-}${PWD//\%/%25}$'\a'
    }

    _vibeterm_runs() {
        emulate -L zsh

        local line=$1

        line=${line//\%/%25}
        line=${line//;/%3B}
        line=${line//$'\n'/%0A}
        line=${line//[[:cntrl:]]/ }
        print -rn -- $'\e]133;C;cmdline_url='$line$'\a'
    }

    _vibeterm_sets_up() {
        emulate -L zsh

        typeset -ga precmd_functions preexec_functions

        precmd_functions=(${precmd_functions:#_vibeterm_sets_up})

        if [[ $PS1 != *"133;"* ]]; then
            precmd_functions=(_vibeterm_ended $precmd_functions _vibeterm_begins)
            preexec_functions+=(_vibeterm_runs)
            _vibeterm_begins
        fi

        unfunction _vibeterm_sets_up
    }

    typeset -ga precmd_functions
    precmd_functions+=(_vibeterm_sets_up)
fi

if [[ -r ${ZDOTDIR-$HOME}/.zshenv ]]; then
    source ${ZDOTDIR-$HOME}/.zshenv
fi
